use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use uuid::Uuid;

use crate::error::{CoreError, Result};
use crate::migrations;
use crate::sync::record::record as sync_record;
use crate::sync::Field;
use posthaste_model::*;

const DRAFT_SLOT: &str = "capture";
pub(crate) const SETTINGS_KEY: &str = "settings";
const FOCUSED_NOTE_KEY: &str = "focused_note";
const DEFAULT_LIMIT: u32 = 200;
const MAX_LIMIT: u32 = 1000;
const MAX_CATEGORY_CHARS: usize = 40;
/// Every query that reads notes selects these, from `notes`. The last four are
/// computed so lists say whether a note has more inside without loading it,
/// and how much of it is ticked. The step counts are correlated subqueries
/// over the `(note_id, rank, id)` index, over live steps only.
pub(crate) const NOTE_COLUMNS: &str =
    "id, content, status, category, source, created_at, updated_at, completed_at, archived_at, \
     details != '', (SELECT COUNT(*) FROM attachments a WHERE a.note_id = notes.id), later_at, \
     (SELECT COUNT(*) FROM note_steps s WHERE s.note_id = notes.id AND s.deleted_at IS NULL), \
     (SELECT COUNT(*) FROM note_steps s WHERE s.note_id = notes.id AND s.deleted_at IS NULL \
        AND s.done = 1)";

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// The Posthaste database. One instance owns the single connection.
pub struct Db {
    conn: Connection,
    path: Option<PathBuf>,
}

impl Db {
    /// Opens (creating if needed) the database at `path` and brings its
    /// schema up to date.
    pub fn open(path: &Path) -> Result<Db> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let conn = Connection::open(path).map_err(|source| CoreError::Open {
            path: path.to_path_buf(),
            source,
        })?;
        Self::init(conn, Some(path.to_path_buf()))
    }

    pub fn open_in_memory() -> Result<Db> {
        Self::init(Connection::open_in_memory()?, None)
    }

    fn init(mut conn: Connection, path: Option<PathBuf>) -> Result<Db> {
        conn.busy_timeout(Duration::from_secs(5))?;
        // WAL keeps readers and the writer out of each other's way; FULL makes
        // every commit durable before we tell the user a note is saved.
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|source| match &path {
                Some(p) => CoreError::Open {
                    path: p.clone(),
                    source,
                },
                None => CoreError::Sqlite(source),
            })?;
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        migrations::migrate(&mut conn, path.as_deref())?;
        Ok(Db { conn, path })
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    // ---- notes -----------------------------------------------------------

    pub fn create_note(&mut self, new: NewNote) -> Result<Note> {
        self.create_note_at(new, now_ms())
    }

    pub fn create_note_at(&mut self, new: NewNote, now: i64) -> Result<Note> {
        let tx = self.conn.transaction()?;
        let note = insert_note(&tx, new, now)?;
        let mut fields = vec![Field::Created, Field::Content];
        if note.category.is_some() {
            fields.push(Field::Category);
        }
        sync_record(&tx, &note.id, &fields, now)?;
        tx.commit()?;
        Ok(note)
    }

    /// Saves a note from the capture window and clears the capture draft in
    /// the same transaction: either both happen or neither does.
    pub fn capture_note(&mut self, new: NewNote) -> Result<Note> {
        self.capture_note_at(new, now_ms())
    }

    pub fn capture_note_at(&mut self, new: NewNote, now: i64) -> Result<Note> {
        let tx = self.conn.transaction()?;
        let note = insert_note(&tx, new, now)?;
        tx.execute("DELETE FROM drafts WHERE id = ?1", [DRAFT_SLOT])?;
        let mut fields = vec![Field::Created, Field::Content];
        if note.category.is_some() {
            fields.push(Field::Category);
        }
        sync_record(&tx, &note.id, &fields, now)?;
        tx.commit()?;
        Ok(note)
    }

    pub fn get_note(&self, id: &str) -> Result<Note> {
        self.conn
            .query_row(
                &format!("SELECT {NOTE_COLUMNS} FROM notes WHERE id = ?1 AND deleted_at IS NULL"),
                [id],
                note_from_row,
            )
            .optional()?
            .ok_or(CoreError::NotFound)
    }

    pub fn update_note(&mut self, id: &str, content: &str, category: Option<&str>) -> Result<Note> {
        self.update_note_at(id, content, category, now_ms())
    }

    pub fn update_note_at(
        &mut self,
        id: &str,
        content: &str,
        category: Option<&str>,
        now: i64,
    ) -> Result<Note> {
        let content = clean_content(content)?;
        let category = clean_category(category);
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE notes SET content = ?1, category = ?2, updated_at = ?3
             WHERE id = ?4 AND deleted_at IS NULL",
            params![content, category, now, id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        sync_record(&tx, id, &[Field::Content, Field::Category], now)?;
        tx.commit()?;
        self.get_note(id)
    }

    pub fn set_status(&mut self, id: &str, status: Status) -> Result<Note> {
        self.set_status_at(id, status, now_ms())
    }

    pub fn set_status_at(&mut self, id: &str, status: Status, now: i64) -> Result<Note> {
        let sql = match status {
            // Any status change takes a note out of Later.
            Status::Inbox => {
                "UPDATE notes SET status = 'inbox', completed_at = NULL, archived_at = NULL,
                 later_at = NULL, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL"
            }
            Status::Completed => {
                "UPDATE notes SET status = 'completed', completed_at = ?1, archived_at = NULL,
                 later_at = NULL, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL"
            }
            Status::Archived => {
                "UPDATE notes SET status = 'archived', archived_at = ?1,
                 later_at = NULL, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL"
            }
        };
        let tx = self.conn.transaction()?;
        if tx.execute(sql, params![now, id])? == 0 {
            return Err(CoreError::NotFound);
        }
        sync_record(&tx, id, &[Field::Status, Field::Later], now)?;
        tx.commit()?;
        self.get_note(id)
    }

    /// Parks a note in Later (`later = true`) or brings it back. Parking
    /// reopens a finished or archived note, since only open notes wait in
    /// Later. Nothing ever brings a note back by itself.
    pub fn set_later(&mut self, id: &str, later: bool) -> Result<Note> {
        self.set_later_at(id, later, now_ms())
    }

    pub fn set_later_at(&mut self, id: &str, later: bool, now: i64) -> Result<Note> {
        let tx = self.conn.transaction()?;
        let changed = if later {
            tx.execute(
                "UPDATE notes SET status = 'inbox', completed_at = NULL, archived_at = NULL,
                 later_at = ?1, updated_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
                params![now, id],
            )?
        } else {
            tx.execute(
                "UPDATE notes SET later_at = NULL, updated_at = ?1
                 WHERE id = ?2 AND deleted_at IS NULL",
                params![now, id],
            )?
        };
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        if later {
            sync_record(&tx, id, &[Field::Status, Field::Later], now)?;
        } else {
            sync_record(&tx, id, &[Field::Later], now)?;
        }
        tx.commit()?;
        self.get_note(id)
    }

    /// Moves a note to the trash. It stays recoverable with
    /// [`Db::restore_trashed`] until [`Db::purge_trashed`] removes it.
    pub fn trash_note(&mut self, id: &str) -> Result<()> {
        self.trash_note_at(id, now_ms())
    }

    pub fn trash_note_at(&mut self, id: &str, now: i64) -> Result<()> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE notes SET deleted_at = ?1 WHERE id = ?2 AND deleted_at IS NULL",
            params![now, id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        sync_record(&tx, id, &[Field::Deleted], now)?;
        tx.commit()?;
        Ok(())
    }

    /// Restores a trashed note that is still within the keep time. Only
    /// `deleted_at` changes: status, Later and files come back as they were.
    pub fn restore_trashed_at(&mut self, id: &str, now: i64) -> Result<Note> {
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "UPDATE notes SET deleted_at = NULL
             WHERE id = ?1 AND deleted_at IS NOT NULL AND deleted_at >= ?2",
            params![id, now - TRASH_RETENTION_MS],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        sync_record(&tx, id, &[Field::Deleted], now)?;
        tx.commit()?;
        self.get_note(id)
    }

    /// The trash, newest deletion first. Notes past the keep time are left
    /// out even before the launch purge erases them.
    pub fn list_trashed(&self) -> Result<Vec<TrashedNote>> {
        self.list_trashed_at(now_ms())
    }

    pub fn list_trashed_at(&self, now: i64) -> Result<Vec<TrashedNote>> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {NOTE_COLUMNS}, deleted_at FROM notes
             WHERE deleted_at IS NOT NULL AND deleted_at >= ?1
             ORDER BY deleted_at DESC, seq DESC"
        ))?;
        let rows = stmt.query_map([now - TRASH_RETENTION_MS], |r| {
            Ok(TrashedNote {
                note: note_from_row(r)?,
                deleted_at: r.get(14)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Erases one trashed note for good, with its files and search entry.
    pub fn purge_note(&mut self, id: &str) -> Result<()> {
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let changed = tx.execute(
            "DELETE FROM notes WHERE id = ?1 AND deleted_at IS NOT NULL",
            [id],
        )?;
        if changed == 0 {
            return Err(CoreError::NotFound);
        }
        sync_record(&tx, id, &[Field::Purged], now)?;
        tx.commit()?;
        Ok(())
    }

    /// Erases for good the trashed notes the user was shown: deleted no later
    /// than `up_to` (the newest deletion in the list) and still restorable.
    /// A note deleted since, with its Undo still on screen, is spared; expired
    /// ones are left to the launch purge. Returns how many.
    pub fn empty_trash_at(&mut self, up_to: i64, now: i64) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM notes
                 WHERE deleted_at IS NOT NULL AND deleted_at <= ?1 AND deleted_at >= ?2",
            )?;
            let rows = stmt
                .query_map(params![up_to, now - TRASH_RETENTION_MS], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let count = tx.execute(
            "DELETE FROM notes
             WHERE deleted_at IS NOT NULL AND deleted_at <= ?1 AND deleted_at >= ?2",
            params![up_to, now - TRASH_RETENTION_MS],
        )?;
        for id in &ids {
            sync_record(&tx, id, &[Field::Purged], now)?;
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn restore_trashed(&mut self, id: &str) -> Result<Note> {
        self.restore_trashed_at(id, now_ms())
    }

    /// Permanently removes notes trashed before `cutoff`. Returns how many.
    pub fn purge_trashed(&mut self, cutoff: i64) -> Result<usize> {
        let now = now_ms();
        let tx = self.conn.transaction()?;
        let ids: Vec<String> = {
            let mut stmt = tx
                .prepare("SELECT id FROM notes WHERE deleted_at IS NOT NULL AND deleted_at < ?1")?;
            let rows = stmt
                .query_map([cutoff], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let count = tx.execute(
            "DELETE FROM notes WHERE deleted_at IS NOT NULL AND deleted_at < ?1",
            [cutoff],
        )?;
        for id in &ids {
            sync_record(&tx, id, &[Field::Purged], now)?;
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn list_notes(&self, q: &NoteQuery) -> Result<Vec<Note>> {
        let mut sql = format!("SELECT {NOTE_COLUMNS} FROM notes WHERE deleted_at IS NULL");
        let mut args: Vec<Value> = Vec::new();

        // Cleaned like a saved category, so "  #Work " matches what capture stored.
        if let Some(category) = clean_category(q.category.as_deref()) {
            sql.push_str(" AND category = ?");
            args.push(Value::Text(category));
        }
        let text = q.text.trim();
        if !text.is_empty() {
            match fts_query(text) {
                Some(m) => {
                    // One MATCH covers the note's own text and its steps':
                    // the placeholder index is shared by both subqueries.
                    let at = args.len() + 1;
                    sql.push_str(&format!(
                        " AND (seq IN (SELECT rowid FROM notes_fts WHERE notes_fts MATCH ?{at}) \
                         OR id IN (SELECT note_id FROM note_steps \
                             WHERE deleted_at IS NULL \
                               AND seq IN (SELECT rowid FROM steps_fts WHERE steps_fts MATCH ?{at})))"
                    ));
                    args.push(Value::Text(m));
                }
                // Nothing indexable (only punctuation): fall back to a
                // literal substring match.
                None => {
                    sql.push_str(" AND content LIKE ? ESCAPE '\\'");
                    args.push(Value::Text(format!("%{}%", like_escape(text))));
                }
            }
        }
        if !q.statuses.is_empty() {
            let marks = vec!["?"; q.statuses.len()].join(", ");
            sql.push_str(&format!(" AND status IN ({marks})"));
            args.extend(q.statuses.iter().map(|s| Value::Text(s.as_str().into())));
        }
        match q.later {
            Some(true) => sql.push_str(" AND later_at IS NOT NULL"),
            Some(false) => sql.push_str(" AND later_at IS NULL"),
            None => {}
        }
        if let Some(from) = q.created_from {
            sql.push_str(" AND created_at >= ?");
            args.push(Value::Integer(from));
        }
        if let Some(to) = q.created_to {
            sql.push_str(" AND created_at < ?");
            args.push(Value::Integer(to));
        }
        sql.push_str(" ORDER BY created_at DESC, seq DESC LIMIT ? OFFSET ?");
        args.push(Value::Integer(
            q.limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT) as i64,
        ));
        args.push(Value::Integer(q.offset.unwrap_or(0) as i64));

        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map(params_from_iter(args), note_from_row)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// Sidebar counts. `today_from..today_to` is the caller's local day in UTC ms.
    pub fn counts(&self, today_from: i64, today_to: i64) -> Result<Counts> {
        self.counts_at(today_from, today_to, now_ms())
    }

    pub fn counts_at(&self, today_from: i64, today_to: i64, now: i64) -> Result<Counts> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT
               (SELECT COUNT(*) FROM notes
                WHERE deleted_at IS NULL AND status = 'inbox' AND later_at IS NULL),
               (SELECT COUNT(*) FROM notes
                WHERE deleted_at IS NULL AND created_at >= ?1 AND created_at < ?2
                  AND later_at IS NULL),
               (SELECT COUNT(*) FROM notes
                WHERE deleted_at IS NULL AND status = 'inbox' AND later_at IS NOT NULL),
               (SELECT COUNT(*) FROM notes
                WHERE deleted_at IS NULL AND status IN ('completed', 'archived')),
               (SELECT COUNT(*) FROM notes
                WHERE deleted_at IS NOT NULL AND deleted_at >= ?3)",
        )?;
        Ok(stmt.query_row(
            params![today_from, today_to, now - TRASH_RETENTION_MS],
            |r| {
                Ok(Counts {
                    inbox: r.get(0)?,
                    today: r.get(1)?,
                    later: r.get(2)?,
                    archive: r.get(3)?,
                    trash: r.get(4)?,
                })
            },
        )?)
    }

    /// Categories in use, most used first.
    pub fn categories(&self) -> Result<Vec<String>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT category FROM notes
             WHERE deleted_at IS NULL AND category IS NOT NULL
             GROUP BY category ORDER BY COUNT(*) DESC, category LIMIT 50",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// How many live notes use each category, most used first, then name.
    /// The same rules as [`Db::categories`].
    pub fn category_counts(&self) -> Result<Vec<CategoryCount>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT category, COUNT(*) FROM notes
             WHERE deleted_at IS NULL AND category IS NOT NULL
             GROUP BY category ORDER BY COUNT(*) DESC, category LIMIT 50",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(CategoryCount {
                name: r.get(0)?,
                count: r.get::<_, i64>(1)? as u32,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// What the Today window shows. `day_from..day_to` is the caller's local
    /// day in UTC ms, exactly as [`Db::counts`] takes it. Membership:
    /// carried = open and created before the day; today = created in the day,
    /// or completed within it however long ago it was written. Each list is
    /// capped at [`GLANCE_GROUP_LIMIT`]; `done` and `total` never are.
    pub fn glance(&self, day_from: i64, day_to: i64) -> Result<Glance> {
        let mut carried = self.conn.prepare_cached(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE deleted_at IS NULL AND status != 'archived' AND later_at IS NULL
               AND status = 'inbox' AND created_at < ?1
             ORDER BY created_at DESC, seq DESC LIMIT ?2"
        ))?;
        let carried = carried
            .query_map(params![day_from, GLANCE_GROUP_LIMIT], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut today = self.conn.prepare_cached(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE deleted_at IS NULL AND status != 'archived' AND later_at IS NULL
               AND (
                 (created_at >= ?1 AND created_at < ?2)
                 OR (status = 'completed' AND completed_at >= ?1 AND completed_at < ?2)
               )
             ORDER BY (status = 'inbox') DESC, created_at DESC, seq DESC
             LIMIT ?3"
        ))?;
        let today = today
            .query_map(params![day_from, day_to, GLANCE_GROUP_LIMIT], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let (done, total) = self.conn.query_row(
            "SELECT COALESCE(SUM(status = 'completed'), 0), COUNT(*)
             FROM notes
             WHERE deleted_at IS NULL AND status != 'archived' AND later_at IS NULL
               AND (
                 (status = 'inbox' AND created_at < ?1)
                 OR (created_at >= ?1 AND created_at < ?2)
                 OR (status = 'completed' AND completed_at >= ?1 AND completed_at < ?2)
               )",
            params![day_from, day_to],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )?;

        Ok(Glance {
            carried,
            today,
            done,
            total,
        })
    }

    /// The glance for any day. When `now` falls inside the day, the live
    /// rules of [`Db::glance`] apply. For a day that has ended, the plate is
    /// rebuilt from timestamps as it stood then: a note finished, archived or
    /// parked after the day still shows; one finished, archived or parked
    /// before it does not. Only the latest of each timestamp is stored, so a
    /// note reopened since loses its earlier history. Nothing is written.
    pub fn glance_at(&self, day_from: i64, day_to: i64, now: i64) -> Result<Glance> {
        if now < day_to {
            return self.glance(day_from, day_to);
        }
        // Still on the plate at the start of the day.
        const KEPT: &str = "deleted_at IS NULL
               AND NOT (archived_at IS NOT NULL AND archived_at < ?1)
               AND NOT (later_at IS NOT NULL AND later_at < ?1)";
        let mut carried = self.conn.prepare_cached(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE {KEPT} AND created_at < ?1
               AND NOT (completed_at IS NOT NULL AND completed_at < ?2)
             ORDER BY created_at DESC, seq DESC LIMIT ?3"
        ))?;
        // Finished during the day: listed with the day, as on the live day.
        let carried = carried
            .query_map(params![day_from, day_to, GLANCE_GROUP_LIMIT], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut today = self.conn.prepare_cached(&format!(
            "SELECT {NOTE_COLUMNS} FROM notes
             WHERE {KEPT}
               AND (
                 (created_at >= ?1 AND created_at < ?2)
                 OR (completed_at >= ?1 AND completed_at < ?2)
               )
             ORDER BY (completed_at IS NULL OR completed_at >= ?2) DESC,
                      created_at DESC, seq DESC
             LIMIT ?3"
        ))?;
        let today = today
            .query_map(params![day_from, day_to, GLANCE_GROUP_LIMIT], note_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let (done, total) = self.conn.query_row(
            &format!(
                "SELECT COALESCE(SUM(completed_at IS NOT NULL AND completed_at < ?2), 0),
                        COUNT(*)
                 FROM notes
                 WHERE {KEPT}
                   AND (
                     (created_at < ?1 AND NOT (completed_at IS NOT NULL AND completed_at < ?1))
                     OR (created_at >= ?1 AND created_at < ?2)
                     OR (completed_at >= ?1 AND completed_at < ?2)
                   )"
            ),
            params![day_from, day_to],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
        )?;

        Ok(Glance {
            carried,
            today,
            done,
            total,
        })
    }

    /// Notes captured per day. `edges` are ascending local day starts
    /// followed by the end of the last day, so n+1 edges give n marks.
    /// Trashed notes are not counted; archived ones are, as done.
    pub fn day_marks(&self, edges: &[i64]) -> Result<Vec<DayMark>> {
        if edges.len() < 2 {
            return Ok(Vec::new());
        }
        let mut marks = vec![DayMark { total: 0, open: 0 }; edges.len() - 1];
        let mut stmt = self.conn.prepare_cached(
            "SELECT created_at, status = 'inbox' AND later_at IS NULL FROM notes
             WHERE deleted_at IS NULL AND created_at >= ?1 AND created_at < ?2",
        )?;
        let rows = stmt.query_map(params![edges[0], edges[edges.len() - 1]], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, bool>(1)?))
        })?;
        for row in rows {
            let (created, open) = row?;
            let i = edges.partition_point(|&e| e <= created) - 1;
            if let Some(m) = marks.get_mut(i) {
                m.total += 1;
                m.open += i64::from(open);
            }
        }
        Ok(marks)
    }

    // ---- drafts ----------------------------------------------------------

    /// Persists the in-progress capture. Empty content clears the draft.
    pub fn save_draft(&mut self, content: &str, category: Option<&str>) -> Result<()> {
        self.save_draft_at(content, category, now_ms())
    }

    pub fn save_draft_at(&mut self, content: &str, category: Option<&str>, now: i64) -> Result<()> {
        if content.trim().is_empty() {
            return self.clear_draft();
        }
        self.conn.execute(
            "INSERT INTO drafts (id, content, category, updated_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (id) DO UPDATE SET
               content = excluded.content,
               category = excluded.category,
               updated_at = excluded.updated_at",
            params![DRAFT_SLOT, content, clean_category(category), now],
        )?;
        Ok(())
    }

    /// Returns the capture draft, dropping it first if it is older than the
    /// retention setting allows.
    pub fn load_draft(&mut self, retention: DraftRetention) -> Result<Option<Draft>> {
        self.load_draft_at(retention, now_ms())
    }

    pub fn load_draft_at(&mut self, retention: DraftRetention, now: i64) -> Result<Option<Draft>> {
        if let Some(max_age) = retention.max_age_ms() {
            self.conn.execute(
                "DELETE FROM drafts WHERE id = ?1 AND updated_at < ?2",
                params![DRAFT_SLOT, now - max_age],
            )?;
        }
        Ok(self
            .conn
            .query_row(
                "SELECT content, category, updated_at FROM drafts WHERE id = ?1",
                [DRAFT_SLOT],
                |r| {
                    Ok(Draft {
                        content: r.get(0)?,
                        category: r.get(1)?,
                        updated_at: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn clear_draft(&mut self) -> Result<()> {
        self.conn
            .execute("DELETE FROM drafts WHERE id = ?1", [DRAFT_SLOT])?;
        Ok(())
    }

    // ---- settings --------------------------------------------------------

    pub fn load_settings(&self) -> Result<Settings> {
        let raw: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [SETTINGS_KEY],
                |r| r.get(0),
            )
            .optional()?;
        Ok(match raw {
            // A corrupt blob must not lock the user out of their notes.
            Some(json) => parse_settings(&json).unwrap_or_else(|e| {
                log::warn!("stored settings unreadable, using defaults: {e}");
                Settings::default()
            }),
            None => Settings::default(),
        })
    }

    pub fn save_settings(&mut self, settings: &Settings) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![SETTINGS_KEY, serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    // ---- secrets -------------------------------------------------------------

    /// A secret kept in the database, for systems with no usable keychain.
    /// Stored apart from the settings blob, which the interface can see.
    pub fn secret_get(&self, name: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [secret_key(name)],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn secret_set(&mut self, name: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![secret_key(name), value],
        )?;
        Ok(())
    }

    pub fn secret_delete(&mut self, name: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM settings WHERE key = ?1", [secret_key(name)])?;
        Ok(())
    }

    // ---- focus ---------------------------------------------------------------

    /// The open note currently pinned to the floating focus pill, if any.
    /// Clears the stored id if that note was completed, archived, parked in
    /// Later, or deleted.
    pub fn focused_note(&mut self) -> Result<Option<Note>> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                [FOCUSED_NOTE_KEY],
                |r| r.get(0),
            )
            .optional()?;
        let Some(id) = id else {
            return Ok(None);
        };
        match self.get_note(&id) {
            Ok(note) if note.status == Status::Inbox && note.later_at.is_none() => Ok(Some(note)),
            Ok(_) | Err(CoreError::NotFound) => {
                self.conn
                    .execute("DELETE FROM settings WHERE key = ?1", [FOCUSED_NOTE_KEY])?;
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    /// Pins an open, non-later note to the floating focus pill, or clears it
    /// when `id` is `None`.
    pub fn set_focused_note(&mut self, id: Option<&str>) -> Result<Option<Note>> {
        let Some(id) = id else {
            self.conn
                .execute("DELETE FROM settings WHERE key = ?1", [FOCUSED_NOTE_KEY])?;
            return Ok(None);
        };
        let note = self.get_note(id)?;
        if note.status != Status::Inbox || note.later_at.is_some() {
            self.conn
                .execute("DELETE FROM settings WHERE key = ?1", [FOCUSED_NOTE_KEY])?;
            return Ok(None);
        }
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![FOCUSED_NOTE_KEY, &note.id],
        )?;
        Ok(Some(note))
    }

    // ---- data management -------------------------------------------------

    pub fn info(&self) -> Result<DataInfo> {
        let size_bytes = self
            .path
            .as_ref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| m.len())
            .unwrap_or(0);
        Ok(DataInfo {
            path: self
                .path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_else(|| ":memory:".into()),
            size_bytes,
            note_count: self.conn.query_row(
                "SELECT COUNT(*) FROM notes WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )?,
            schema_version: migrations::schema_version(&self.conn)?,
        })
    }

    /// Writes a consistent snapshot of the whole database to `dest`.
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if dest.exists() {
            std::fs::remove_file(dest)?;
        }
        self.conn
            .execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()])?;
        Ok(())
    }

    /// Deletes every note, draft, look, look asset, sync metadata and setting,
    /// then compacts the file so the removed text does not linger on disk.
    pub fn clear_all(&mut self) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute_batch(
            "DELETE FROM notes; DELETE FROM drafts; DELETE FROM settings; DELETE FROM looks;
             DELETE FROM look_assets; DELETE FROM sync_fields; DELETE FROM sync_peers;
             DELETE FROM projects; DELETE FROM pages;",
        )?;
        tx.commit()?;
        self.conn.execute_batch("VACUUM;")?;
        Ok(())
    }

    pub(crate) fn conn(&self) -> &Connection {
        &self.conn
    }

    pub(crate) fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }
}

fn insert_note(conn: &Connection, new: NewNote, now: i64) -> Result<Note> {
    let note = Note {
        id: Uuid::now_v7().to_string(),
        content: clean_content(&new.content)?,
        status: Status::Inbox,
        category: clean_category(new.category.as_deref()),
        source: new
            .source
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        created_at: now,
        updated_at: now,
        completed_at: None,
        archived_at: None,
        has_details: false,
        attachment_count: 0,
        step_total: 0,
        step_done: 0,
        later_at: None,
    };
    conn.execute(
        "INSERT INTO notes (id, content, status, category, source, created_at, updated_at)
         VALUES (?1, ?2, 'inbox', ?3, ?4, ?5, ?5)",
        params![note.id, note.content, note.category, note.source, now],
    )?;
    Ok(note)
}

pub(crate) fn note_from_row(r: &Row<'_>) -> rusqlite::Result<Note> {
    let status: String = r.get(2)?;
    Ok(Note {
        id: r.get(0)?,
        content: r.get(1)?,
        status: Status::parse(&status).unwrap_or(Status::Inbox),
        category: r.get(3)?,
        source: r.get(4)?,
        created_at: r.get(5)?,
        updated_at: r.get(6)?,
        completed_at: r.get(7)?,
        archived_at: r.get(8)?,
        has_details: r.get(9)?,
        attachment_count: r.get(10)?,
        later_at: r.get(11)?,
        step_total: r.get::<_, i64>(12)?.max(0) as u32,
        step_done: r.get::<_, i64>(13)?.max(0) as u32,
    })
}

pub(crate) fn clean_content(content: &str) -> Result<String> {
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return Err(CoreError::EmptyContent);
    }
    Ok(trimmed.replace("\r\n", "\n"))
}

pub(crate) fn clean_category(category: Option<&str>) -> Option<String> {
    let c = category?.trim().trim_start_matches('#').trim();
    if c.is_empty() {
        return None;
    }
    Some(c.chars().take(MAX_CATEGORY_CHARS).collect())
}

/// Turns free text into an FTS5 query: every word must match, each as a
/// prefix, so results narrow as the user types. Returns `None` when the text
/// has nothing the tokenizer would index.
fn fts_query(text: &str) -> Option<String> {
    let terms: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{t}\"*"))
        .collect();
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" "))
    }
}

fn like_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// AI providers that were offered once and have shut down.
pub const RETIRED_AI_PROVIDERS: &[&str] = &["github"];

/// Reads stored settings. Today shared the capture window's position before
/// it had its own, so a blob without one starts Today where capture is.
pub(crate) fn parse_settings(json: &str) -> serde_json::Result<Settings> {
    let value: serde_json::Value = serde_json::from_str(json)?;
    let has_today_position = value.get("today_position").is_some();
    let mut settings: Settings = serde_json::from_value(value)?;
    if !has_today_position {
        settings.today_position = settings.capture_position;
    }
    // A provider that no longer exists reverts to off.
    for retired in RETIRED_AI_PROVIDERS {
        if settings.ai_provider == *retired {
            settings.ai_provider = "none".into();
        }
        settings.ai_models.remove(*retired);
        settings.ai_base_urls.remove(*retired);
    }
    // Before 0.3.2 one model setting served whichever provider was on.
    let legacy_model = std::mem::take(&mut settings.ai_model);
    if !legacy_model.trim().is_empty() && settings.ai_provider != "none" {
        settings
            .ai_models
            .entry(settings.ai_provider.clone())
            .or_insert(legacy_model);
    }
    Ok(settings)
}

fn secret_key(name: &str) -> String {
    format!("secret:{name}")
}
