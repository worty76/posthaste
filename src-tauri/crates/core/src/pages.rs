//! Storage for timeless project notes (`pages`), separate from the daily
//! to-do loop.

use posthaste_model::{
    Page, PageImage, MAX_ATTACHMENTS_PER_NOTE, MAX_ATTACHMENT_BYTES, MAX_DETAILS_CHARS,
};
use rusqlite::{params, OptionalExtension};
use uuid::Uuid;

use crate::db::{now_ms, Db};
use crate::error::{CoreError, Result};

const LAST_PAGE_KEY: &str = "last_page_id";
const MAX_PAGE_TITLE_CHARS: usize = 200;
const MAX_PAGE_CATEGORY_CHARS: usize = 24;

fn clean_project(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .map(|s| s.trim_start_matches('#').trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(40).collect())
}

fn clean_category(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(MAX_PAGE_CATEGORY_CHARS).collect())
}

fn clean_title(raw: &str) -> String {
    raw.trim()
        .lines()
        .next()
        .unwrap_or("")
        .trim()
        .chars()
        .take(MAX_PAGE_TITLE_CHARS)
        .collect()
}

fn check_body(body: &str) -> Result<()> {
    if body.chars().count() > MAX_DETAILS_CHARS {
        return Err(CoreError::DetailsTooLong);
    }
    Ok(())
}

fn row_to_page(r: &rusqlite::Row<'_>) -> rusqlite::Result<Page> {
    Ok(Page {
        id: r.get(0)?,
        title: r.get(1)?,
        body: r.get(2)?,
        project: r.get(3)?,
        category: r.get(4)?,
        pinned_at: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

impl Db {
    pub fn create_page(
        &mut self,
        title: &str,
        body: &str,
        project: Option<&str>,
        category: Option<&str>,
    ) -> Result<Page> {
        self.create_page_at(title, body, project, category, now_ms())
    }

    pub fn create_page_at(
        &mut self,
        title: &str,
        body: &str,
        project: Option<&str>,
        category: Option<&str>,
        now: i64,
    ) -> Result<Page> {
        check_body(body)?;
        let id = Uuid::now_v7().to_string();
        let title = clean_title(title);
        let project = clean_project(project);
        let category = clean_category(category);
        self.conn().execute(
            "INSERT INTO pages (id, title, body, project, category, pinned_at, created_at, updated_at, deleted_at)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?6, NULL)",
            params![&id, &title, body, &project, &category, now],
        )?;
        self.set_last_page_id(Some(&id))?;
        self.get_page(&id)
    }

    pub fn get_page(&self, id: &str) -> Result<Page> {
        self.conn()
            .query_row(
                "SELECT id, title, body, project, category, pinned_at, created_at, updated_at
                 FROM pages
                 WHERE id = ?1 AND deleted_at IS NULL",
                [id],
                row_to_page,
            )
            .optional()?
            .ok_or(CoreError::NotFound)
    }

    pub fn list_pages(&self, project: Option<&str>, search: Option<&str>) -> Result<Vec<Page>> {
        let project = clean_project(project);
        let query = search.map(str::trim).filter(|s| !s.is_empty());

        let mut sql = String::from(
            "SELECT id, title, body, project, category, pinned_at, created_at, updated_at
             FROM pages
             WHERE deleted_at IS NULL",
        );
        let mut args: Vec<rusqlite::types::Value> = Vec::new();
        if let Some(p) = project {
            args.push(rusqlite::types::Value::Text(p));
            sql.push_str(&format!(" AND project = ?{}", args.len()));
        }
        if let Some(q) = query {
            let pattern = format!("%{}%", q.to_lowercase());
            args.push(rusqlite::types::Value::Text(pattern));
            let idx = args.len();
            sql.push_str(&format!(
                " AND (lower(title) LIKE ?{idx} OR lower(body) LIKE ?{idx} OR lower(COALESCE(category, '')) LIKE ?{idx})"
            ));
        }
        sql.push_str(" ORDER BY (pinned_at IS NOT NULL) DESC, pinned_at DESC, updated_at DESC");

        let mut stmt = self.conn().prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(args), row_to_page)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn update_page(
        &mut self,
        id: &str,
        title: &str,
        body: &str,
        project: Option<&str>,
        category: Option<&str>,
    ) -> Result<Page> {
        self.update_page_at(id, title, body, project, category, now_ms())
    }

    pub fn update_page_at(
        &mut self,
        id: &str,
        title: &str,
        body: &str,
        project: Option<&str>,
        category: Option<&str>,
        now: i64,
    ) -> Result<Page> {
        check_body(body)?;
        let title = clean_title(title);
        let project = clean_project(project);
        let category = clean_category(category);
        let changed = self.conn().execute(
            "UPDATE pages
             SET title = ?1, body = ?2, project = ?3, category = ?4, updated_at = ?5
             WHERE id = ?6 AND deleted_at IS NULL",
            params![&title, body, &project, &category, now, id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        self.get_page(id)
    }

    pub fn set_page_pinned(&mut self, id: &str, pinned: bool) -> Result<Page> {
        self.set_page_pinned_at(id, pinned, now_ms())
    }

    pub fn set_page_pinned_at(&mut self, id: &str, pinned: bool, now: i64) -> Result<Page> {
        let pinned_at = pinned.then_some(now);
        let changed = self.conn().execute(
            "UPDATE pages SET pinned_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![pinned_at, id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        self.get_page(id)
    }

    pub fn delete_page(&mut self, id: &str) -> Result<()> {
        self.delete_page_at(id, now_ms())
    }

    pub fn delete_page_at(&mut self, id: &str, now: i64) -> Result<()> {
        let changed = self.conn().execute(
            "UPDATE pages SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![now, id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        if self.last_page_id()?.as_deref() == Some(id) {
            self.set_last_page_id(None)?;
        }
        Ok(())
    }

    /// Returns the last project note viewed in the floating Notes window, if it
    /// still exists. Clears the stored id if it was deleted.
    pub fn last_page_id(&mut self) -> Result<Option<String>> {
        let id: Option<String> = self
            .conn()
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [LAST_PAGE_KEY],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else {
            return Ok(None);
        };
        match self.get_page(&id) {
            Ok(_) => Ok(Some(id)),
            Err(CoreError::NotFound) => {
                self.conn()
                    .execute("DELETE FROM settings WHERE key = ?1", [LAST_PAGE_KEY])?;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    pub fn set_last_page_id(&mut self, id: Option<&str>) -> Result<()> {
        let Some(id) = id else {
            self.conn()
                .execute("DELETE FROM settings WHERE key = ?1", [LAST_PAGE_KEY])?;
            return Ok(());
        };
        let _ = self.get_page(id)?;
        self.conn().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![LAST_PAGE_KEY, id],
        )?;
        Ok(())
    }

    pub fn add_page_image(&mut self, page_id: &str, mime: &str, bytes: &[u8]) -> Result<PageImage> {
        self.add_page_image_at(page_id, mime, bytes, now_ms())
    }

    pub fn add_page_image_at(
        &mut self,
        page_id: &str,
        mime: &str,
        bytes: &[u8],
        now: i64,
    ) -> Result<PageImage> {
        if bytes.is_empty() {
            return Err(CoreError::AttachmentEmpty);
        }
        if bytes.len() > MAX_ATTACHMENT_BYTES {
            return Err(CoreError::AttachmentTooLarge {
                size_mb: format!("{:.1}", bytes.len() as f64 / (1024.0 * 1024.0)),
            });
        }
        let mime = clean_image_mime(mime);
        let tx = self.conn_mut().transaction()?;
        let live: Option<i64> = tx
            .query_row(
                "SELECT (SELECT COUNT(*) FROM page_images WHERE page_id = ?1)
                 FROM pages WHERE id = ?1 AND deleted_at IS NULL",
                [page_id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(count) = live else {
            return Err(CoreError::NotFound);
        };
        if count as usize >= MAX_ATTACHMENTS_PER_NOTE {
            return Err(CoreError::TooManyAttachments);
        }
        let image = PageImage {
            id: Uuid::now_v7().to_string(),
            page_id: page_id.to_string(),
            mime,
            size: bytes.len() as u64,
            created_at: now,
        };
        tx.execute(
            "INSERT INTO page_images (id, page_id, mime, size, data, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                image.id,
                image.page_id,
                image.mime,
                image.size as i64,
                bytes,
                now
            ],
        )?;
        tx.execute(
            "UPDATE pages SET updated_at = ?1 WHERE id = ?2",
            params![now, page_id],
        )?;
        tx.commit()?;
        Ok(image)
    }

    pub fn list_page_images(&self, page_id: &str) -> Result<Vec<PageImage>> {
        let mut stmt = self.conn().prepare_cached(
            "SELECT i.id, i.page_id, i.mime, i.size, i.created_at
             FROM page_images i
             JOIN pages p ON p.id = i.page_id
             WHERE i.page_id = ?1 AND p.deleted_at IS NULL
             ORDER BY i.created_at, i.id",
        )?;
        let rows = stmt
            .query_map([page_id], page_image_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn page_image_bytes(&self, id: &str) -> Result<(PageImage, Vec<u8>)> {
        self.conn()
            .query_row(
                "SELECT i.id, i.page_id, i.mime, i.size, i.created_at, i.data
                 FROM page_images i
                 JOIN pages p ON p.id = i.page_id
                 WHERE i.id = ?1 AND p.deleted_at IS NULL",
                [id],
                |r| Ok((page_image_from_row(r)?, r.get(5)?)),
            )
            .optional()?
            .ok_or(CoreError::NotFound)
    }

    pub fn remove_page_image(&mut self, id: &str) -> Result<()> {
        let changed = self
            .conn()
            .execute("DELETE FROM page_images WHERE id = ?1", [id])?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        Ok(())
    }
}

fn clean_image_mime(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.starts_with("image/") && trimmed.len() <= 64 {
        trimmed
    } else {
        "image/png".to_string()
    }
}

fn page_image_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PageImage> {
    Ok(PageImage {
        id: r.get(0)?,
        page_id: r.get(1)?,
        mime: r.get(2)?,
        size: r.get::<_, i64>(3)?.max(0) as u64,
        created_at: r.get(4)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_crud_pin_filter_and_last_page_memory() {
        let mut db = Db::open_in_memory().unwrap();
        assert_eq!(db.last_page_id().unwrap(), None);

        let a = db
            .create_page_at(
                "Deploy steps",
                "rsync out/",
                Some("Posthaste"),
                Some("Deploy"),
                1_000,
            )
            .unwrap();
        let b = db
            .create_page_at(
                "Schema ideas",
                "Postgres 17",
                Some("Hibi"),
                Some("Spec"),
                2_000,
            )
            .unwrap();
        assert_eq!(a.category.as_deref(), Some("Deploy"));
        assert_eq!(db.last_page_id().unwrap().as_deref(), Some(b.id.as_str()));

        // Recent first until pinned.
        let all = db.list_pages(None, None).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, b.id);

        // Pinning puts `a` first.
        let a = db.set_page_pinned_at(&a.id, true, 3_000).unwrap();
        assert!(a.pinned_at.is_some());
        let all = db.list_pages(None, None).unwrap();
        assert_eq!(all[0].id, a.id);

        // Project and search filtering.
        let hibi = db.list_pages(Some("Hibi"), None).unwrap();
        assert_eq!(hibi.len(), 1);
        assert_eq!(hibi[0].id, b.id);
        let found = db.list_pages(None, Some("rsync")).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, a.id);

        // Updating preserves id and updates body/project/category.
        let updated = db
            .update_page_at(
                &a.id,
                "Deploy guide",
                "rsync -az out/",
                Some("Hibi"),
                Some("Ops"),
                4_000,
            )
            .unwrap();
        assert_eq!(updated.title, "Deploy guide");
        assert_eq!(updated.project.as_deref(), Some("Hibi"));
        assert_eq!(updated.category.as_deref(), Some("Ops"));
        assert_eq!(db.list_pages(None, Some("ops")).unwrap().len(), 1);

        // Deleting last_page clears remembered id.
        db.set_last_page_id(Some(&b.id)).unwrap();
        db.delete_page_at(&b.id, 5_000).unwrap();
        assert_eq!(db.last_page_id().unwrap(), None);
        assert_eq!(db.list_pages(None, None).unwrap().len(), 1);

        // Renaming and clearing a project updates pages.project too.
        db.create_project_at("Hibi", 5_100).unwrap();
        db.rename_project_at("Hibi", "HibiApp", false, 5_200)
            .unwrap();
        assert_eq!(
            db.get_page(&a.id).unwrap().project.as_deref(),
            Some("HibiApp")
        );
        db.clear_project_at("HibiApp", 5_300).unwrap();
        assert_eq!(db.get_page(&a.id).unwrap().project, None);
        // Deleting a page hides its images from lookups.
        let img_page = db
            .create_page_at("With shots", "", Some("Posthaste"), None, 6_000)
            .unwrap();
        let img = db
            .add_page_image_at(&img_page.id, "image/png", &[137, 80, 78, 71], 6_100)
            .unwrap();
        assert_eq!(img.mime, "image/png");
        assert_eq!(img.size, 4);
        assert_eq!(db.list_page_images(&img_page.id).unwrap().len(), 1);
        let (meta, bytes) = db.page_image_bytes(&img.id).unwrap();
        assert_eq!(meta.id, img.id);
        assert_eq!(bytes, vec![137, 80, 78, 71]);
        db.remove_page_image(&img.id).unwrap();
        assert!(db.list_page_images(&img_page.id).unwrap().is_empty());
        assert!(matches!(
            db.add_page_image_at(&img_page.id, "image/png", &[], 6_200),
            Err(CoreError::AttachmentEmpty)
        ));
    }
}
