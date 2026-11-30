//! Transport-agnostic sync session state machine and length-prefixed JSON
//! message framing.
//!
//! Batches are 500 changes. A side sends `Ack` only after `apply_changes` has
//! committed, and advances `sent_up_to` only when it receives `Ack`, so a
//! connection dropped mid-session resumes cleanly without duplicates or skips.

use std::collections::VecDeque;

use posthaste_model::MAX_ATTACHMENT_BYTES;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, Result};
use crate::sync::merge::{ApplyReport, Change, StepChange};
use crate::sync::pages::{b64_decode, b64_encode, PageImageMeta, PageSyncRecord, BLOB_CHUNK_BYTES};
use crate::Db;

pub const PROTOCOL_VERSION: u32 = 1;
/// This build announces the steps capability during the handshake. An older
/// build's serde ignores the unknown `capabilities` key on the wire.
pub const CAP_STEPS: &str = "steps";
/// Announces support for syncing Project Notes (`pages`) and their inline
/// pasted images (`page_images`).
pub const CAP_PAGES: &str = "pages";
pub const BATCH_SIZE: usize = 500;
pub const MAX_FRAME_BYTES: usize = 1024 * 1024; // 1 MiB

/// Wire messages exchanged over any reliable byte stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello {
        protocol: u32,
        device_id: String,
        name: String,
        pair_secret: Option<String>,
        /// Capabilities this build has. Absent on pre-steps builds, which
        /// ignore the key on both sides of the wire.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        capabilities: Vec<String>,
    },
    Batch {
        changes: Vec<Change>,
        /// Step changes, sent only to peers that announced the steps
        /// capability.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        steps: Vec<StepChange>,
        up_to: i64,
        more: bool,
    },
    Ack {
        up_to: i64,
    },
    /// Project notes and metadata for their pasted images (bytes are pulled on demand).
    PagesSync {
        pages: Vec<PageSyncRecord>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        images: Vec<PageImageMeta>,
    },
    /// Peer has all pages and needs no image blobs.
    PagesAck,
    /// Peer requests specific missing image blobs by ID.
    WantPageImages {
        ids: Vec<String>,
    },
    /// One chunk of a pasted image blob, base64-encoded inside JSON.
    PageImageChunk {
        meta: PageImageMeta,
        offset: usize,
        data_b64: String,
        done: bool,
    },
    /// Acknowledges receipt (and SQLite commit on the final chunk) of a blob chunk.
    PageImageChunkAck,
    Done,
    Refused {
        reason: String,
    },
}

/// Encodes a message as a 4-byte big-endian length prefix followed by JSON.
pub fn encode_frame(msg: &Message) -> Result<Vec<u8>> {
    let body = serde_json::to_vec(msg)?;
    if body.len() > MAX_FRAME_BYTES {
        return Err(CoreError::InvalidImport(format!(
            "sync frame too large ({} bytes)",
            body.len()
        )));
    }
    let len = (body.len() as u32).to_be_bytes();
    let mut out = Vec::with_capacity(4 + body.len());
    out.extend_from_slice(&len);
    out.extend_from_slice(&body);
    Ok(out)
}

/// Decodes a single frame from a byte slice, checking the 1 MiB size limit
/// before reading or parsing the body.
pub fn decode_frame(bytes: &[u8]) -> Result<Message> {
    if bytes.len() < 4 {
        return Err(CoreError::InvalidImport(
            "sync frame header truncated".into(),
        ));
    }
    let len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    if len > MAX_FRAME_BYTES {
        return Err(CoreError::InvalidImport(format!(
            "sync frame exceeds {MAX_FRAME_BYTES} byte limit"
        )));
    }
    if bytes.len() < 4 + len {
        return Err(CoreError::InvalidImport("sync frame body truncated".into()));
    }
    Ok(serde_json::from_slice(&bytes[4..4 + len])?)
}

/// Checks a 4-byte big-endian frame length header against `MAX_FRAME_BYTES`.
pub fn check_frame_len(len: usize) -> Result<usize> {
    if len > MAX_FRAME_BYTES {
        return Err(CoreError::InvalidImport(format!(
            "sync frame exceeds {MAX_FRAME_BYTES} byte limit"
        )));
    }
    Ok(len)
}

/// Pure state machine for one bidirectional sync session with a single peer.
#[derive(Debug)]
pub struct Session {
    local_device: String,
    local_name: String,
    peer_device: String,
    pair_secret: Option<String>,
    peer_verified: bool,
    peer_name: Option<String>,
    /// The peer announced the steps capability, so it may receive step
    /// changes.
    send_steps: bool,
    /// The peer announced the pages capability, so it may receive project notes
    /// and pasted image blobs.
    send_pages: bool,
    sent_pages: bool,
    pending_blob_ids: VecDeque<String>,
    current_send_blob: Option<(PageImageMeta, Vec<u8>, usize)>,
    incoming_blob: Option<(PageImageMeta, Vec<u8>)>,
    next_send_since: i64,
    in_flight_up_to: Option<i64>,
    sent_done: bool,
    received_done: bool,
    refused: Option<String>,
    total_applied: usize,
    total_conflicts: usize,
}

impl Session {
    pub fn new(local_device: impl Into<String>, peer_device: impl Into<String>) -> Self {
        Self {
            local_device: local_device.into(),
            local_name: String::new(),
            peer_device: peer_device.into(),
            pair_secret: None,
            peer_verified: false,
            peer_name: None,
            send_steps: false,
            send_pages: false,
            sent_pages: false,
            pending_blob_ids: VecDeque::new(),
            current_send_blob: None,
            incoming_blob: None,
            next_send_since: 0,
            in_flight_up_to: None,
            sent_done: false,
            received_done: false,
            refused: None,
            total_applied: 0,
            total_conflicts: 0,
        }
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.local_name = name.into();
        self
    }

    pub fn with_pair_secret(mut self, secret: impl Into<String>) -> Self {
        self.pair_secret = Some(secret.into());
        self
    }

    pub fn is_finished(&self) -> bool {
        self.refused.is_some() || (self.sent_done && self.received_done)
    }

    pub fn refused_reason(&self) -> Option<&str> {
        self.refused.as_deref()
    }

    pub fn peer_name(&self) -> Option<&str> {
        self.peer_name.as_deref()
    }

    pub fn total_applied(&self) -> usize {
        self.total_applied
    }

    pub fn total_conflicts(&self) -> usize {
        self.total_conflicts
    }

    /// Starts the session by emitting our `Hello`. Does not read any notes
    /// until the peer's `Hello` is verified.
    pub fn start(&mut self, db: &Db) -> Result<Vec<Message>> {
        if let Some(peer) = db.get_peer(&self.peer_device)? {
            self.next_send_since = peer.sent_up_to;
        }
        Ok(vec![Message::Hello {
            protocol: PROTOCOL_VERSION,
            device_id: self.local_device.clone(),
            name: self.local_name.clone(),
            pair_secret: self.pair_secret.clone(),
            capabilities: vec![CAP_STEPS.to_owned(), CAP_PAGES.to_owned()],
        }])
    }

    /// Handles one incoming message from the peer and returns the outgoing
    /// messages to send next.
    pub fn on_message(&mut self, db: &mut Db, msg: Message, now_ms: i64) -> Result<Vec<Message>> {
        self.on_message_with_pairing(db, msg, now_ms, |_, _| false)
    }

    /// Like [`Session::on_message`], with a callback that validates a
    /// one-time pairing secret when an unpaired device presents one.
    pub fn on_message_with_pairing<F>(
        &mut self,
        db: &mut Db,
        msg: Message,
        now_ms: i64,
        mut verify_pair: F,
    ) -> Result<Vec<Message>>
    where
        F: FnMut(&str, &str) -> bool,
    {
        if self.refused.is_some() {
            return Ok(Vec::new());
        }

        match msg {
            Message::Hello {
                protocol,
                device_id,
                name,
                pair_secret,
                capabilities,
            } => {
                if protocol != PROTOCOL_VERSION {
                    let reason = format!("unsupported protocol {protocol}");
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                if device_id != self.peer_device {
                    let reason = "device id mismatch".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }

                let paired = db.is_paired(&device_id)?;
                if !paired {
                    let accepted = pair_secret
                        .as_deref()
                        .is_some_and(|secret| verify_pair(&device_id, secret));
                    if !accepted {
                        let reason = "device is not paired".to_string();
                        self.refused = Some(reason.clone());
                        return Ok(vec![Message::Refused { reason }]);
                    }
                    let display_name = if name.trim().is_empty() {
                        "Other computer"
                    } else {
                        name.trim()
                    };
                    db.upsert_peer(&device_id, display_name, &[], now_ms)?;
                }

                self.peer_verified = true;
                self.send_steps = capabilities.iter().any(|c| c == CAP_STEPS);
                self.send_pages = capabilities.iter().any(|c| c == CAP_PAGES);
                if !name.trim().is_empty() {
                    self.peer_name = Some(name);
                }
                if let Some(peer) = db.get_peer(&self.peer_device)? {
                    self.next_send_since = peer.sent_up_to;
                    // Steps withheld from this peer before it upgraded are
                    // all sent now; merging is idempotent, so ordinary note
                    // changes in the rewound range simply replay.
                    if self.send_steps {
                        if let Some(from) = peer.steps_resend_from {
                            self.next_send_since = self.next_send_since.min(from - 1);
                        }
                    }
                }

                self.next_send_message(db)
            }

            Message::Batch {
                changes,
                steps,
                up_to,
                more: _,
            } => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                let report: ApplyReport =
                    db.apply_changes(&self.peer_device, &changes, &steps, now_ms)?;
                self.total_applied += report.applied;
                self.total_conflicts += report.conflicts;
                db.update_peer_sync_time(&self.peer_device, now_ms)?;
                Ok(vec![Message::Ack { up_to }])
            }

            Message::Ack { up_to } => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                db.update_peer_sent_up_to(&self.peer_device, up_to, now_ms)?;
                self.next_send_since = self.next_send_since.max(up_to);
                self.in_flight_up_to = None;
                self.next_send_message(db)
            }

            Message::PagesSync { pages, images } => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                let (applied, missing) = db.apply_pages_sync(&pages, &images, now_ms)?;
                self.total_applied += applied;
                db.update_peer_sync_time(&self.peer_device, now_ms)?;
                if missing.is_empty() {
                    Ok(vec![Message::PagesAck])
                } else {
                    Ok(vec![Message::WantPageImages { ids: missing }])
                }
            }

            Message::PagesAck => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                self.finish_sending(db)
            }

            Message::WantPageImages { ids } => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                self.pending_blob_ids.extend(ids);
                self.send_next_blob_chunk(db)
            }

            Message::PageImageChunk {
                meta,
                offset,
                data_b64,
                done,
            } => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                let chunk = b64_decode(&data_b64)?;
                if offset + chunk.len() > MAX_ATTACHMENT_BYTES {
                    let reason = "image blob exceeds size limit".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                if offset == 0 {
                    let mut buf =
                        Vec::with_capacity((meta.size as usize).min(MAX_ATTACHMENT_BYTES));
                    buf.extend_from_slice(&chunk);
                    self.incoming_blob = Some((meta, buf));
                } else if let Some((cur_meta, buf)) = self.incoming_blob.as_mut() {
                    if cur_meta.id == meta.id && buf.len() == offset {
                        buf.extend_from_slice(&chunk);
                    }
                }
                if done {
                    if let Some((cur_meta, bytes)) = self.incoming_blob.take() {
                        if db.store_synced_page_image(&cur_meta, &bytes)? {
                            self.total_applied += 1;
                        }
                    }
                    db.update_peer_sync_time(&self.peer_device, now_ms)?;
                }
                Ok(vec![Message::PageImageChunkAck])
            }

            Message::PageImageChunkAck => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                self.send_next_blob_chunk(db)
            }

            Message::Done => {
                if !self.peer_verified {
                    let reason = "missing hello".to_string();
                    self.refused = Some(reason.clone());
                    return Ok(vec![Message::Refused { reason }]);
                }
                self.received_done = true;
                db.update_peer_sync_time(&self.peer_device, now_ms)?;
                Ok(Vec::new())
            }

            Message::Refused { reason } => {
                self.refused = Some(reason);
                Ok(Vec::new())
            }
        }
    }

    fn next_send_message(&mut self, db: &mut Db) -> Result<Vec<Message>> {
        if self.sent_done || self.in_flight_up_to.is_some() {
            return Ok(Vec::new());
        }
        // Changes that share one seq are one write and never split across a
        // page, so `changes` and `steps` here are whole writes.
        let export = db.changes_since(self.next_send_since, BATCH_SIZE, self.send_steps)?;
        if let Some(withheld) = export.withheld_from {
            db.mark_steps_withheld(&self.peer_device, withheld)?;
        }
        let more = export.changes.len() > BATCH_SIZE || !export.steps.is_empty();
        let (mut changes, mut steps) = (export.changes, export.steps);
        if !changes.is_empty() || !steps.is_empty() {
            self.in_flight_up_to = Some(export.up_to);
            return Ok(vec![Message::Batch {
                changes: std::mem::take(&mut changes),
                steps: std::mem::take(&mut steps),
                up_to: export.up_to,
                more,
            }]);
        }
        if self.send_pages && !self.sent_pages {
            self.sent_pages = true;
            let (pages, images) = db.export_pages_for_sync()?;
            if !pages.is_empty() || !images.is_empty() {
                return Ok(vec![Message::PagesSync { pages, images }]);
            }
        }
        self.finish_sending(db)
    }

    fn send_next_blob_chunk(&mut self, db: &mut Db) -> Result<Vec<Message>> {
        loop {
            if self.current_send_blob.is_none() {
                let Some(next_id) = self.pending_blob_ids.pop_front() else {
                    return self.finish_sending(db);
                };
                match db.page_image_bytes(&next_id) {
                    Ok((img, bytes)) => {
                        let meta = PageImageMeta {
                            id: img.id,
                            page_id: img.page_id,
                            mime: img.mime,
                            size: img.size,
                            created_at: img.created_at,
                        };
                        self.current_send_blob = Some((meta, bytes, 0));
                    }
                    // Image was deleted locally before we streamed it; skip cleanly.
                    Err(CoreError::NotFound) => continue,
                    Err(e) => return Err(e),
                }
            }
            let Some((meta, bytes, offset)) = self.current_send_blob.as_mut() else {
                continue;
            };
            let start = *offset;
            let end = (start + BLOB_CHUNK_BYTES).min(bytes.len());
            let data_b64 = b64_encode(&bytes[start..end]);
            let done = end >= bytes.len();
            let msg = Message::PageImageChunk {
                meta: meta.clone(),
                offset: start,
                data_b64,
                done,
            };
            if done {
                self.current_send_blob = None;
            } else {
                *offset = end;
            }
            return Ok(vec![msg]);
        }
    }

    fn finish_sending(&mut self, db: &mut Db) -> Result<Vec<Message>> {
        // Nothing sendable is left. With a steps-capable peer the withheld
        // marker has served its purpose once everything was acknowledged.
        self.sent_done = true;
        if self.send_steps {
            db.clear_steps_resend_from(&self.peer_device)?;
        }
        Ok(vec![Message::Done])
    }
}
