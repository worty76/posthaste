-- Timeless project notes (pages), separate from the daily to-do loop.
CREATE TABLE pages (
    id         TEXT    PRIMARY KEY,
    title      TEXT    NOT NULL DEFAULT '',
    body       TEXT    NOT NULL DEFAULT '',
    project    TEXT,
    pinned_at  INTEGER,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    deleted_at INTEGER
);

CREATE INDEX pages_live_order
    ON pages (project, pinned_at DESC, updated_at DESC)
    WHERE deleted_at IS NULL;
