-- Images pasted directly into timeless project notes (`pages`).

CREATE TABLE IF NOT EXISTS page_images (
    id          TEXT PRIMARY KEY,
    page_id     TEXT NOT NULL REFERENCES pages(id) ON DELETE CASCADE,
    mime        TEXT NOT NULL,
    size        INTEGER NOT NULL,
    data        BLOB NOT NULL,
    created_at  INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_page_images_page
    ON page_images (page_id, created_at, id);
