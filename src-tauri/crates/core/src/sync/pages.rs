//! Peer-to-peer sync helpers for Project Notes (`pages`) and their inline
//! pasted images (`page_images`).

use std::collections::HashSet;

use posthaste_model::MAX_ATTACHMENT_BYTES;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::Db;

/// Raw-byte chunk size when streaming a pasted image over a sync session.
/// 256 KiB raw base64-encodes to ~342 KiB, staying well under the 1 MiB frame limit.
pub const BLOB_CHUNK_BYTES: usize = 256 * 1024;

/// Wire representation of one project note, including soft-delete tombstones so
/// deletions propagate to paired devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageSyncRecord {
    pub id: String,
    pub title: String,
    pub body: String,
    pub project: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    pub pinned_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
}

/// Lightweight metadata for one pasted image on a live project note.
/// Bytes are fetched separately in chunks only when the peer lacks this `id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageImageMeta {
    pub id: String,
    pub page_id: String,
    pub mime: String,
    pub size: u64,
    pub created_at: i64,
}

impl Db {
    /// Exports every project note (including soft-delete tombstones) and the
    /// metadata of every image belonging to a live page.
    pub fn export_pages_for_sync(&self) -> Result<(Vec<PageSyncRecord>, Vec<PageImageMeta>)> {
        let mut page_stmt = self.conn().prepare_cached(
            "SELECT id, title, body, project, category, pinned_at, created_at, updated_at, deleted_at
             FROM pages
             ORDER BY updated_at ASC, id ASC",
        )?;
        let pages = page_stmt
            .query_map([], |r| {
                Ok(PageSyncRecord {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    body: r.get(2)?,
                    project: r.get(3)?,
                    category: r.get(4)?,
                    pinned_at: r.get(5)?,
                    created_at: r.get(6)?,
                    updated_at: r.get(7)?,
                    deleted_at: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut img_stmt = self.conn().prepare_cached(
            "SELECT i.id, i.page_id, i.mime, i.size, i.created_at
             FROM page_images i
             JOIN pages p ON p.id = i.page_id
             WHERE p.deleted_at IS NULL
             ORDER BY i.created_at ASC, i.id ASC",
        )?;
        let images = img_stmt
            .query_map([], |r| {
                Ok(PageImageMeta {
                    id: r.get(0)?,
                    page_id: r.get(1)?,
                    mime: r.get(2)?,
                    size: r.get::<_, i64>(3)?.max(0) as u64,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        Ok((pages, images))
    }

    /// Merges incoming project notes by newest `updated_at` and returns
    /// `(applied_count, missing_image_ids)` so the session can pull only images
    /// this device does not already have.
    pub fn apply_pages_sync(
        &mut self,
        pages: &[PageSyncRecord],
        images: &[PageImageMeta],
        now_ms: i64,
    ) -> Result<(usize, Vec<String>)> {
        let tx = self.conn_mut().transaction()?;
        let mut applied = 0usize;

        for p in pages {
            if let Some(proj) = p.project.as_deref() {
                let trimmed = proj.trim();
                if !trimmed.is_empty() {
                    tx.execute(
                        "INSERT OR IGNORE INTO projects (name, archived_at, created_at)
                         VALUES (?1, NULL, ?2)",
                        params![trimmed, now_ms],
                    )?;
                }
            }

            let existing: Option<(i64, Option<i64>)> = tx
                .query_row(
                    "SELECT updated_at, deleted_at FROM pages WHERE id = ?1",
                    [&p.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;

            match existing {
                None => {
                    tx.execute(
                        "INSERT INTO pages
                         (id, title, body, project, category, pinned_at, created_at, updated_at, deleted_at)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                        params![
                            p.id,
                            p.title,
                            p.body,
                            p.project,
                            p.category,
                            p.pinned_at,
                            p.created_at,
                            p.updated_at,
                            p.deleted_at,
                        ],
                    )?;
                    applied += 1;
                }
                Some((local_updated, local_deleted)) => {
                    // Newest edit wins; soft-delete wins on equal timestamp.
                    let incoming_wins = p.updated_at > local_updated
                        || (p.updated_at == local_updated
                            && p.deleted_at.is_some()
                            && local_deleted.is_none());
                    if incoming_wins {
                        tx.execute(
                            "UPDATE pages
                             SET title = ?1, body = ?2, project = ?3, category = ?4,
                                 pinned_at = ?5, updated_at = ?6, deleted_at = ?7
                             WHERE id = ?8",
                            params![
                                p.title,
                                p.body,
                                p.project,
                                p.category,
                                p.pinned_at,
                                p.updated_at,
                                p.deleted_at,
                                p.id,
                            ],
                        )?;
                        applied += 1;
                    }
                }
            }
        }

        // Determine which image IDs belong to a live page and are missing locally.
        let mut missing = Vec::new();
        let mut seen = HashSet::new();
        for img in images {
            if img.size as usize > MAX_ATTACHMENT_BYTES || !seen.insert(img.id.clone()) {
                continue;
            }
            let page_live: bool = tx
                .query_row(
                    "SELECT 1 FROM pages WHERE id = ?1 AND deleted_at IS NULL",
                    [&img.page_id],
                    |_| Ok(true),
                )
                .optional()?
                .unwrap_or(false);
            if !page_live {
                continue;
            }
            let have_img: bool = tx
                .query_row("SELECT 1 FROM page_images WHERE id = ?1", [&img.id], |_| {
                    Ok(true)
                })
                .optional()?
                .unwrap_or(false);
            if !have_img {
                missing.push(img.id.clone());
            }
        }

        tx.commit()?;
        Ok((applied, missing))
    }

    /// Stores a complete image blob received from a paired peer. Returns `true`
    /// if a new row was inserted.
    pub fn store_synced_page_image(&mut self, meta: &PageImageMeta, bytes: &[u8]) -> Result<bool> {
        if bytes.is_empty() || bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(CoreError::InvalidImport(
                "synced image size out of range".into(),
            ));
        }
        let tx = self.conn_mut().transaction()?;
        let page_exists: bool = tx
            .query_row("SELECT 1 FROM pages WHERE id = ?1", [&meta.page_id], |_| {
                Ok(true)
            })
            .optional()?
            .unwrap_or(false);
        if !page_exists {
            return Ok(false);
        }
        let mime = if meta.mime.starts_with("image/") && meta.mime.len() <= 64 {
            meta.mime.as_str()
        } else {
            "image/png"
        };
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO page_images (id, page_id, mime, size, data, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                meta.id,
                meta.page_id,
                mime,
                bytes.len() as i64,
                bytes,
                meta.created_at
            ],
        )?;
        tx.commit()?;
        Ok(inserted > 0)
    }
}

const B64_ALPHA: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub(crate) fn b64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHA[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHA[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHA[((n >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHA[(n & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(crate) fn b64_decode(input: &str) -> Result<Vec<u8>> {
    fn val(b: u8) -> Option<u32> {
        match b {
            b'A'..=b'Z' => Some((b - b'A') as u32),
            b'a'..=b'z' => Some((b - b'a' + 26) as u32),
            b'0'..=b'9' => Some((b - b'0' + 52) as u32),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let bytes = input.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return Err(CoreError::InvalidImport("invalid base64 length".into()));
    }
    let mut out = Vec::with_capacity((bytes.len() / 4) * 3);
    for chunk in bytes.as_chunks::<4>().0 {
        let v0 = val(chunk[0]).ok_or_else(|| CoreError::InvalidImport("bad base64".into()))?;
        let v1 = val(chunk[1]).ok_or_else(|| CoreError::InvalidImport("bad base64".into()))?;
        let pad2 = chunk[2] == b'=';
        let pad3 = chunk[3] == b'=';
        let v2 = if pad2 {
            0
        } else {
            val(chunk[2]).ok_or_else(|| CoreError::InvalidImport("bad base64".into()))?
        };
        let v3 = if pad3 {
            0
        } else {
            val(chunk[3]).ok_or_else(|| CoreError::InvalidImport("bad base64".into()))?
        };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xff) as u8);
        if !pad2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if !pad3 {
            out.push((n & 0xff) as u8);
        }
    }
    Ok(out)
}
