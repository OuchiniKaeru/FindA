-- Content search index (schema version 2)
-- FTS5 virtual table and triggers are created in Rust so the trigram
-- tokenizer can be disabled when the build does not support it.

CREATE TABLE IF NOT EXISTS file_contents (
    file_id INTEGER PRIMARY KEY REFERENCES files(id) ON DELETE CASCADE,
    content TEXT NOT NULL,
    indexed_at INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_file_contents_indexed_at ON file_contents(indexed_at);
