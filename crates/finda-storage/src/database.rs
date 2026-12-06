//! SQLite 接続・マイグレーション・FTS5 trigram 対応判定。

use std::path::Path;

use rusqlite::Connection;
use tracing::warn;

use crate::migrations::MIGRATIONS;
use finda_core::errors::{FindAError, Result};

/// trigram トークナイザが利用可能な場合に作成する FTS 定義。
const FTS_SCHEMA: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS files_fts
USING fts5(name, path, content='files', content_rowid='id', tokenize='trigram');

CREATE TRIGGER IF NOT EXISTS files_ai AFTER INSERT ON files BEGIN
    INSERT INTO files_fts(rowid, name, path) VALUES (new.id, new.name, new.path);
END;

CREATE TRIGGER IF NOT EXISTS files_ad AFTER DELETE ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name, path)
    VALUES ('delete', old.id, old.name, old.path);
END;

CREATE TRIGGER IF NOT EXISTS files_au AFTER UPDATE ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, name, path)
    VALUES ('delete', old.id, old.name, old.path);
    INSERT INTO files_fts(rowid, name, path) VALUES (new.id, new.name, new.path);
END;
"#;

/// 内容検索用 FTS5 trigram 定義（files_fts と同じく実行時に生成）。
const CONTENT_FTS_SCHEMA: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS content_fts
USING fts5(content, content='file_contents', content_rowid='file_id', tokenize='trigram');

CREATE TRIGGER IF NOT EXISTS content_ai AFTER INSERT ON file_contents BEGIN
    INSERT INTO content_fts(rowid, content) VALUES (new.file_id, new.content);
END;

CREATE TRIGGER IF NOT EXISTS content_ad AFTER DELETE ON file_contents BEGIN
    INSERT INTO content_fts(content_fts, rowid, content)
    VALUES ('delete', old.file_id, old.content);
END;

CREATE TRIGGER IF NOT EXISTS content_au AFTER UPDATE ON file_contents BEGIN
    INSERT INTO content_fts(content_fts, rowid, content)
    VALUES ('delete', old.file_id, old.content);
    INSERT INTO content_fts(rowid, content) VALUES (new.file_id, new.content);
END;
"#;

/// データベースを開き、スキーマを適用する。
pub fn open_database(path: &Path) -> Result<Connection> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(FindAError::Io)?;
    }
    let conn = Connection::open(path)
        .map_err(|e| FindAError::Database(format!("failed to open {}: {e}", path.display())))?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()
        .map_err(|e| FindAError::Database(format!("failed to open in-memory DB: {e}")))?;
    configure(&conn)?;
    migrate(&conn)?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA busy_timeout=5000;
         PRAGMA synchronous=NORMAL;
         PRAGMA foreign_keys=ON;",
    )
    .map_err(|e| FindAError::Database(format!("failed to configure database: {e}")))
}

fn migrate(conn: &Connection) -> Result<()> {
    for (name, sql) in MIGRATIONS {
        conn.execute_batch(sql).map_err(|e| {
            FindAError::Database(format!("migration {name} failed: {e}"))
        })?;
    }
    Ok(())
}

/// FTS5 trigram を試し、失敗した場合は LIKE フォールバックに切り替える。
/// 戻り値は trigram が利用可能かどうか。
pub fn setup_fts(conn: &Connection) -> bool {
    match conn.execute_batch(FTS_SCHEMA) {
        Ok(()) => true,
        Err(e) => {
            warn!("FTS5 trigram is unavailable, falling back to LIKE: {e}");
            false
        }
    }
}

/// 内容検索用の FTS5 trigram を試す。非対応時は LIKE フォールバック。
pub fn setup_content_fts(conn: &Connection) -> bool {
    match conn.execute_batch(CONTENT_FTS_SCHEMA) {
        Ok(()) => true,
        Err(e) => {
            warn!("FTS5 trigram for content is unavailable, falling back to LIKE: {e}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_and_migrate() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("finda.db");
        let conn = open_database(&path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table'", [], |r| r.get(0))
            .unwrap();
        assert!(count >= 4);
        drop(conn);
        assert!(path.exists());
    }

    #[test]
    fn migrates_content_tables() {
        let dir = tempfile::tempdir().unwrap();
        let conn = open_database(&dir.path().join("finda.db")).unwrap();
        setup_fts(&conn);
        setup_content_fts(&conn);
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('file_contents','content_fts')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
    }
}
