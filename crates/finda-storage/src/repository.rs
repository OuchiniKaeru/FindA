//! `IndexSource` の SQLite 実装。SQL はすべてパラメータバインドを使用する。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use finda_core::content::make_snippet;
use finda_core::errors::{FindAError, Result};
use finda_core::models::{
    FileRecord, FileType, IndexSource, IndexStats, MatchKind, QueryTerm, RootInfo, SearchResult,
    ValidatedQuery,
};
use rusqlite::types::Value;
use rusqlite::{params, params_from_iter, Connection, OptionalExtension};

use crate::database::{open_database, open_in_memory, setup_content_fts, setup_fts};

const UPSERT_FILE: &str = r#"
INSERT INTO files
    (path, name, parent_path, extension, is_directory, size, modified_at, created_at, indexed_at, root_id)
VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
ON CONFLICT(path) DO UPDATE SET
    name=excluded.name,
    parent_path=excluded.parent_path,
    extension=excluded.extension,
    is_directory=excluded.is_directory,
    size=excluded.size,
    modified_at=excluded.modified_at,
    created_at=excluded.created_at,
    indexed_at=excluded.indexed_at,
    root_id=excluded.root_id
"#;

const SELECT_FIELDS: &str =
    "f.name, f.path, f.extension, f.is_directory, f.size, f.modified_at";

fn db_error(error: rusqlite::Error) -> FindAError {
    FindAError::Database(format!("SQLite error: {error}"))
}

fn escape_like(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}

fn row_to_result(row: &rusqlite::Row<'_>) -> rusqlite::Result<SearchResult> {
    let is_directory: i64 = row.get(3)?;
    Ok(SearchResult {
        name: row.get(0)?,
        path: row.get(1)?,
        extension: row.get(2)?,
        file_type: if is_directory != 0 {
            FileType::Directory
        } else {
            FileType::File
        },
        size: row.get::<_, i64>(4)? as u64,
        modified_at: row.get(5)?,
        snippet: None,
    })
}

fn row_to_result_with_snippet(
    row: &rusqlite::Row<'_>,
    needle: Option<&str>,
) -> rusqlite::Result<SearchResult> {
    let mut result = row_to_result(row)?;
    if let Some(needle) = needle {
        let content: Option<String> = row.get(6)?;
        result.snippet = content.and_then(|text| make_snippet(&text, needle, 60));
    }
    Ok(result)
}

/// SQLite ベースの `IndexSource`。`Arc` で包んで CLI / GUI から共有する。
pub struct SqliteRepository {
    conn: Mutex<Connection>,
    db_path: Option<PathBuf>,
    fts_trigram: bool,
    fts_trigram_content: bool,
}

impl std::fmt::Debug for SqliteRepository {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SqliteRepository")
            .field("db_path", &self.db_path)
            .field("fts_trigram", &self.fts_trigram)
            .finish()
    }
}

impl SqliteRepository {
    pub fn open(path: &Path) -> Result<Self> {
        let conn = open_database(path)?;
        let fts_trigram = setup_fts(&conn);
        let fts_trigram_content = setup_content_fts(&conn);
        Ok(Self {
            conn: Mutex::new(conn),
            db_path: Some(path.to_path_buf()),
            fts_trigram,
            fts_trigram_content,
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = open_in_memory()?;
        let fts_trigram = setup_fts(&conn);
        let fts_trigram_content = setup_content_fts(&conn);
        Ok(Self {
            conn: Mutex::new(conn),
            db_path: None,
            fts_trigram,
            fts_trigram_content,
        })
    }

    /// FTS5 trigram が利用できない環境では LIKE フォールバックを使用する。
    pub fn is_fts_trigram_available(&self) -> bool {
        self.fts_trigram
    }

    fn lock(&self) -> Result<MutexGuard<'_, Connection>> {
        self.conn
            .lock()
            .map_err(|e| FindAError::Database(format!("database lock poisoned: {e}")))
    }

    fn resolve_root_id(conn: &Connection, root_path: &str) -> Result<i64> {
        let normalized = finda_core::normalize_path(root_path);
        if let Some(id) = conn
            .query_row("SELECT id FROM roots WHERE path = ?1", [&normalized], |r| r.get(0))
            .optional()
            .map_err(db_error)?
        {
            return Ok(id);
        }
        conn.execute(
            "INSERT INTO roots (path, added_at) VALUES (?1, ?2)",
            params![normalized, finda_core::now_millis()],
        )
        .map_err(db_error)?;
        Ok(conn.last_insert_rowid())
    }

    /// 1 つの term を SQL 条件に変換する。全件 term は条件なし（None）。
    fn term_condition(
        &self,
        term: &QueryTerm,
        case_sensitive: bool,
        values: &mut Vec<Value>,
    ) -> Option<String> {
        if term.match_kind == MatchKind::All {
            return None;
        }
        let escaped = escape_like(&term.needle);
        Some(match term.match_kind {
            MatchKind::Contains if self.fts_trigram && !case_sensitive => {
                if term.needle.chars().count() >= 3 {
                    let fts_query = format!("\"{}\"", term.needle.replace('"', "\"\""));
                    values.push(Value::Text(fts_query));
                    "f.rowid IN (SELECT rowid FROM files_fts WHERE files_fts MATCH ?)".to_string()
                } else {
                    let pattern = format!("%{escaped}%");
                    values.push(Value::Text(pattern.clone()));
                    values.push(Value::Text(pattern));
                    "(LOWER(f.name) LIKE ? ESCAPE '\\' OR LOWER(f.path) LIKE ? ESCAPE '\\')"
                        .to_string()
                }
            }
            MatchKind::Contains if case_sensitive => {
                values.push(Value::Text(term.needle.clone()));
                values.push(Value::Text(term.needle.clone()));
                "(instr(f.name, ?) > 0 OR instr(f.path, ?) > 0)".to_string()
            }
            MatchKind::Contains => {
                let pattern = format!("%{escaped}%");
                values.push(Value::Text(pattern.clone()));
                values.push(Value::Text(pattern));
                "(LOWER(f.name) LIKE ? ESCAPE '\\' OR LOWER(f.path) LIKE ? ESCAPE '\\')"
                    .to_string()
            }
            MatchKind::Exact if case_sensitive => {
                values.push(Value::Text(term.needle.clone()));
                values.push(Value::Text(term.needle.clone()));
                "(f.name = ? OR f.path = ?)".to_string()
            }
            MatchKind::Exact => {
                values.push(Value::Text(term.needle.clone()));
                values.push(Value::Text(term.needle.clone()));
                "(f.name = ? COLLATE NOCASE OR f.path = ? COLLATE NOCASE)".to_string()
            }
            MatchKind::Prefix if case_sensitive => {
                let pattern = format!("{escaped}%");
                values.push(Value::Text(pattern.clone()));
                values.push(Value::Text(pattern));
                "(f.name LIKE ? ESCAPE '\\' OR f.path LIKE ? ESCAPE '\\')".to_string()
            }
            MatchKind::Prefix => {
                let pattern = format!("{escaped}%");
                values.push(Value::Text(pattern.clone()));
                values.push(Value::Text(pattern));
                "(LOWER(f.name) LIKE ? ESCAPE '\\' OR LOWER(f.path) LIKE ? ESCAPE '\\')"
                    .to_string()
            }
            MatchKind::All => unreachable!(),
        })
    }

    /// 内容検索用の 1 term 条件。全件 term は条件なし（None）。
    fn content_condition(
        &self,
        term: &QueryTerm,
        case_sensitive: bool,
        values: &mut Vec<Value>,
    ) -> Option<String> {
        if term.match_kind == MatchKind::All {
            return None;
        }
        // 前方一致 / 完全一致は内容では意味が薄いため、部分一致として扱う。
        if self.fts_trigram_content && !case_sensitive && term.needle.chars().count() >= 3 {
            let fts_query = format!("\"{}\"", term.needle.replace('"', "\"\""));
            values.push(Value::Text(fts_query));
            Some("c.file_id IN (SELECT rowid FROM content_fts WHERE content_fts MATCH ?)".to_string())
        } else {
            values.push(Value::Text(format!("%{}%", escape_like(&term.needle))));
            Some("c.content LIKE ? ESCAPE '\\'".to_string())
        }
    }

    fn build_where(&self, query: &ValidatedQuery, values: &mut Vec<Value>) -> String {
        let mut clauses: Vec<String> = Vec::new();

        // OR の各枝（AND 条件の連続）を組み立てる。AND が OR より優先する。
        let mut or_branches: Vec<String> = Vec::new();
        for clause in &query.clauses {
            let mut and_parts: Vec<String> = Vec::new();
            for term in clause {
                let condition = if query.content {
                    self.content_condition(term, query.case_sensitive, values)
                } else {
                    self.term_condition(term, query.case_sensitive, values)
                };
                if let Some(condition) = condition {
                    and_parts.push(condition);
                }
            }
            if !and_parts.is_empty() {
                or_branches.push(format!("({})", and_parts.join(" AND ")));
            }
        }
        if !or_branches.is_empty() {
            clauses.push(format!("({})", or_branches.join(" OR ")));
        } else if query.content {
            // `*` など条件なし: 内容インデックスが存在するファイルに限定する
            clauses.push("c.file_id IS NOT NULL".to_string());
        }

        if let Some(ext) = &query.extension {
            clauses.push("LOWER(f.extension) = ?".to_string());
            values.push(Value::Text(ext.to_ascii_lowercase()));
        }
        match query.file_type {
            FileType::File => {
                clauses.push("f.is_directory = 0".to_string());
            }
            FileType::Directory => {
                clauses.push("f.is_directory = 1".to_string());
            }
            FileType::All => {}
        }
        if let Some(root) = &query.root {
            clauses.push("f.root_id IN (SELECT id FROM roots WHERE path = ?)".to_string());
            values.push(Value::Text(find_a_root_key(root)));
        }

        if clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", clauses.join(" AND "))
        }
    }
}

/// ルート指定は core 側で正規化済み。ここでも同じ正規化を保証する。
fn find_a_root_key(root: &str) -> String {
    finda_core::normalize_path(root)
}

impl IndexSource for SqliteRepository {
    fn search(&self, query: &ValidatedQuery) -> Result<(usize, Vec<SearchResult>)> {
        let conn = self.lock()?;
        let mut values = Vec::new();
        let where_sql = self.build_where(query, &mut values);

        let from_sql = if query.content {
            "FROM files f JOIN file_contents c ON c.file_id = f.id"
        } else {
            "FROM files f"
        };
        let count_sql = format!("SELECT COUNT(*) {from_sql} {where_sql}");
        let total: i64 = conn
            .query_row(&count_sql, params_from_iter(values.iter()), |row| row.get(0))
            .map_err(db_error)?;

        let select_fields = if query.content {
            format!("{SELECT_FIELDS}, c.content")
        } else {
            SELECT_FIELDS.to_string()
        };
        let sql = format!(
            "SELECT {select_fields} {from_sql} {where_sql} \
             ORDER BY LOWER(f.name) ASC, f.path ASC LIMIT ? OFFSET ?"
        );
        values.push(Value::Integer(query.limit as i64));
        values.push(Value::Integer(query.offset as i64));

        let snippet_needle = if query.content {
            query
                .clauses
                .iter()
                .flatten()
                .find(|term| term.match_kind != MatchKind::All)
                .map(|term| term.needle.clone())
        } else {
            None
        };
        let mut stmt = conn.prepare(&sql).map_err(db_error)?;
        let rows = stmt
            .query_map(params_from_iter(values.iter()), |row| {
                row_to_result_with_snippet(row, snippet_needle.as_deref())
            })
            .map_err(db_error)?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row.map_err(db_error)?);
        }
        Ok((total as usize, results))
    }

    fn get_by_path(&self, path: &str) -> Result<Option<SearchResult>> {
        let conn = self.lock()?;
        conn.query_row(
            &format!("SELECT {SELECT_FIELDS} FROM files f WHERE f.path = ?1"),
            [path],
            row_to_result,
        )
        .optional()
        .map_err(db_error)
    }

    fn upsert_files(&self, root_path: &str, files: &[FileRecord]) -> Result<usize> {
        if files.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction().map_err(db_error)?;
        let root_id = Self::resolve_root_id(&tx, root_path)?;
        for file in files {
            tx.execute(
                UPSERT_FILE,
                params![
                    file.path,
                    file.name,
                    file.parent_path,
                    file.extension,
                    file.is_directory as i64,
                    file.size as i64,
                    file.modified_at,
                    file.created_at,
                    file.indexed_at,
                    root_id,
                ],
            )
            .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)?;
        Ok(files.len())
    }

    fn remove_missing(&self, root_path: &str, paths: &[String]) -> Result<usize> {
        let existing = self.paths_for_root(root_path)?;
        let conn = self.lock()?;
        let keep: std::collections::HashSet<&str> =
            paths.iter().map(String::as_str).collect();
        let stale: Vec<&String> = existing
            .iter()
            .filter(|path| !keep.contains(path.as_str()))
            .collect();
        let mut removed = 0usize;
        for chunk in stale.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(", ");
            let sql = format!("DELETE FROM files WHERE path IN ({placeholders})");
            let params = rusqlite::params_from_iter(chunk.iter().map(|p| Value::Text((*p).clone())));
            removed += conn.execute(&sql, params).map_err(db_error)?;
        }
        Ok(removed)
    }

    fn remove_paths(&self, paths: &[String]) -> Result<usize> {
        if paths.is_empty() {
            return Ok(0);
        }
        let conn = self.lock()?;
        let mut removed = 0usize;
        for chunk in paths.chunks(500) {
            let placeholders = vec!["?"; chunk.len()].join(", ");
            let sql = format!("DELETE FROM files WHERE path IN ({placeholders})");
            let params = rusqlite::params_from_iter(chunk.iter().map(|p| Value::Text(p.clone())));
            removed += conn.execute(&sql, params).map_err(db_error)?;
        }
        Ok(removed)
    }

    fn paths_for_root(&self, root_path: &str) -> Result<Vec<String>> {
        let conn = self.lock()?;
        let normalized = find_a_root_key(root_path);
        let mut stmt = conn
            .prepare(
                "SELECT f.path FROM files f \
                 JOIN roots r ON r.id = f.root_id WHERE r.path = ?1",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map([normalized], |row| row.get::<_, String>(0))
            .map_err(db_error)?;
        let mut paths = Vec::new();
        for row in rows {
            paths.push(row.map_err(db_error)?);
        }
        Ok(paths)
    }

    fn signatures_for_root(
        &self,
        root_path: &str,
    ) -> Result<std::collections::HashMap<String, (u64, Option<i64>)>> {
        let conn = self.lock()?;
        let normalized = find_a_root_key(root_path);
        let mut stmt = conn
            .prepare(
                "SELECT f.path, f.size, f.modified_at FROM files f \
                 JOIN roots r ON r.id = f.root_id WHERE r.path = ?1",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map([normalized], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    (
                        row.get::<_, i64>(1)? as u64,
                        row.get::<_, Option<i64>>(2)?,
                    ),
                ))
            })
            .map_err(db_error)?;
        let mut signatures = std::collections::HashMap::new();
        for row in rows {
            let (path, signature) = row.map_err(db_error)?;
            signatures.insert(path, signature);
        }
        Ok(signatures)
    }

    fn upsert_contents(&self, entries: &[(String, Option<String>)]) -> Result<usize> {
        if entries.is_empty() {
            return Ok(0);
        }
        let mut conn = self.lock()?;
        let tx = conn.transaction().map_err(db_error)?;
        let mut count = 0usize;
        for (path, content) in entries {
            let id: Option<i64> = tx
                .query_row("SELECT id FROM files WHERE path = ?1", [path], |r| r.get(0))
                .optional()
                .map_err(db_error)?;
            let Some(id) = id else { continue };
            match content {
                Some(text) => {
                    tx.execute(
                        "INSERT INTO file_contents(file_id, content, indexed_at) VALUES (?1, ?2, ?3) \
                         ON CONFLICT(file_id) DO UPDATE SET \
                         content=excluded.content, indexed_at=excluded.indexed_at",
                        params![id, text, finda_core::now_millis()],
                    )
                    .map_err(db_error)?;
                }
                None => {
                    tx.execute("DELETE FROM file_contents WHERE file_id = ?1", [id])
                        .map_err(db_error)?;
                }
            }
            count += 1;
        }
        tx.commit().map_err(db_error)?;
        Ok(count)
    }

    fn count_contents(&self) -> Result<u64> {
        let conn = self.lock()?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM file_contents", [], |r| r.get(0))
            .map_err(db_error)?;
        Ok(count as u64)
    }

    fn add_root(&self, path: &str) -> Result<i64> {
        let conn = self.lock()?;
        Self::resolve_root_id(&conn, path)
    }

    fn remove_root(&self, path: &str) -> Result<()> {
        let normalized = find_a_root_key(path);
        let mut conn = self.lock()?;
        let tx = conn.transaction().map_err(db_error)?;
        let id: Option<i64> = tx
            .query_row("SELECT id FROM roots WHERE path = ?1", [&normalized], |r| r.get(0))
            .optional()
            .map_err(db_error)?;
        if let Some(id) = id {
            tx.execute("DELETE FROM files WHERE root_id = ?1", [id])
                .map_err(db_error)?;
            tx.execute("DELETE FROM roots WHERE id = ?1", [id])
                .map_err(db_error)?;
        }
        tx.commit().map_err(db_error)
    }

    fn list_roots(&self) -> Result<Vec<RootInfo>> {
        let conn = self.lock()?;
        let mut stmt = conn
            .prepare("SELECT id, path, added_at FROM roots ORDER BY path")
            .map_err(db_error)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(RootInfo {
                    id: row.get(0)?,
                    path: row.get(1)?,
                    added_at: row.get(2)?,
                })
            })
            .map_err(db_error)?;
        let mut roots = Vec::new();
        for row in rows {
            roots.push(row.map_err(db_error)?);
        }
        Ok(roots)
    }

    fn stats(&self) -> Result<IndexStats> {
        let conn = self.lock()?;
        let file_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM files WHERE is_directory = 0", [], |r| r.get(0))
            .map_err(db_error)?;
        let directory_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM files WHERE is_directory = 1", [], |r| r.get(0))
            .map_err(db_error)?;
        let root_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM roots", [], |r| r.get(0))
            .map_err(db_error)?;
        let last_updated_at: Option<i64> = conn
            .query_row("SELECT MAX(finished_at) FROM scan_history", [], |r| r.get(0))
            .map_err(db_error)?;
        let db_size_bytes = self
            .db_path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).ok())
            .map(|metadata| metadata.len())
            .unwrap_or(0);
        let watch_running = conn
            .query_row(
                "SELECT value FROM settings WHERE key = 'watch_running'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .map_err(db_error)?
            .as_deref()
            == Some("true");

        Ok(IndexStats {
            file_count: file_count as u64,
            directory_count: directory_count as u64,
            root_count: root_count as u64,
            db_size_bytes,
            last_updated_at,
            watch_running,
        })
    }

    fn record_scan(&self, root_path: &str, file_count: i64, status: &str) -> Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO scan_history (root_path, file_count, status, finished_at) \
             VALUES (?1, ?2, ?3, ?4)",
            params![
                find_a_root_key(root_path),
                file_count,
                status,
                finda_core::now_millis()
            ],
        )
        .map_err(db_error)?;
        Ok(())
    }

    fn last_scan_at(&self) -> Result<Option<i64>> {
        let conn = self.lock()?;
        let value: Option<Option<i64>> = conn
            .query_row("SELECT MAX(finished_at) FROM scan_history", [], |r| r.get(0))
            .optional()
            .map_err(db_error)?;
        Ok(value.flatten())
    }

    fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        let conn = self.lock()?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) \
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )
        .map_err(db_error)?;
        Ok(())
    }

    fn get_setting(&self, key: &str) -> Result<Option<String>> {
        let conn = self.lock()?;
        conn.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()
            .map_err(db_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finda_core::models::{FileType, SearchMode, SearchRequest};
    use finda_core::search::validate;

    fn record(root: &Path, name: &str, root_id: i64) -> FileRecord {
        let path = root.join(name);
        FileRecord {
            path: path.to_string_lossy().into_owned(),
            name: name.to_string(),
            parent_path: root.to_string_lossy().into_owned(),
            extension: path.extension().map(|e| e.to_string_lossy().into_owned()),
            is_directory: false,
            size: 100,
            modified_at: Some(1_700_000_000),
            created_at: Some(1_700_000_000),
            indexed_at: 1_700_000_000,
            root_id,
        }
    }

    fn query(repo: &SqliteRepository, text: &str) -> (usize, Vec<SearchResult>) {
        let request = SearchRequest {
            mode: SearchMode::Index,
            ..SearchRequest::new(text)
        };
        repo.search(&validate(&request).unwrap()).unwrap()
    }

    #[test]
    fn crud_and_search() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let repo = SqliteRepository::open(&dir.path().join("finda.db")).unwrap();
        let root_id = repo.add_root(&root.to_string_lossy()).unwrap();
        let files = vec![
            record(root, "report.pdf", root_id),
            record(root, "REPORT.xlsx", root_id),
            record(root, "notes.md", root_id),
        ];
        assert_eq!(repo.upsert_files(&root.to_string_lossy(), &files).unwrap(), 3);

        let (total, results) = query(&repo, "report");
        assert_eq!(total, 2);
        assert_eq!(results.len(), 2);
        assert_eq!(query(&repo, "report.pdf$").0, 1);
        assert_eq!(query(&repo, "^note").0, 1);

        let ext_request = SearchRequest {
            extension: Some("XLSX".to_string()),
            mode: SearchMode::Index,
            ..SearchRequest::new("*")
        };
        let (total, results) = repo.search(&validate(&ext_request).unwrap()).unwrap();
        assert_eq!(total, 1);
        assert_eq!(results[0].name, "REPORT.xlsx");

        let dir_request = SearchRequest {
            file_type: FileType::Directory,
            mode: SearchMode::Index,
            ..SearchRequest::new("*")
        };
        assert_eq!(repo.search(&validate(&dir_request).unwrap()).unwrap().0, 0);

        assert!(repo.get_by_path(&files[0].path).unwrap().is_some());
        assert_eq!(repo.remove_paths(&[files[0].path.clone()]).unwrap(), 1);
        assert!(repo.get_by_path(&files[0].path).unwrap().is_none());

        let stats = repo.stats().unwrap();
        assert_eq!(stats.file_count, 2);
        assert_eq!(stats.root_count, 1);

        repo.remove_root(&root.to_string_lossy()).unwrap();
        assert_eq!(repo.list_roots().unwrap().len(), 0);
    }

    #[test]
    fn fts_fallback_or_trigram_both_work() {
        let repo = SqliteRepository::open_in_memory().unwrap();
        let root = Path::new("C:/tmp");
        let root_id = repo.add_root(&root.to_string_lossy()).unwrap();
        let files = vec![record(root, "quarterly_report_2026.pdf", root_id)];
        repo.upsert_files(&root.to_string_lossy(), &files).unwrap();

        let request = SearchRequest {
            mode: SearchMode::Index,
            ..SearchRequest::new("report")
        };
        let result = repo.search(&validate(&request).unwrap()).unwrap();
        // trigram / LIKE のどちらの経路でも同じ結果になる
        assert_eq!(result.0, 1);
    }

    #[test]
    fn content_search_uses_fts_and_like_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let repo = SqliteRepository::open(&dir.path().join("finda.db")).unwrap();
        let root = dir.path().join("docs");
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("spec.md");
        std::fs::write(&path, b"FindA content search specification").unwrap();
        let root_id = repo.add_root(&root.to_string_lossy()).unwrap();
        let file = record(&root, "spec.md", root_id);
        repo.upsert_files(&root.to_string_lossy(), &[file]).unwrap();
        repo.upsert_contents(&[(
            path.to_string_lossy().into_owned(),
            Some("FindA content search specification".to_string()),
        )])
        .unwrap();

        let request = SearchRequest {
            content: true,
            mode: SearchMode::Index,
            ..SearchRequest::new("content search")
        };
        let (total, results) = repo.search(&validate(&request).unwrap()).unwrap();
        assert_eq!(total, 1);
        assert_eq!(results[0].name, "spec.md");
        assert!(results[0]
            .snippet
            .as_ref()
            .unwrap()
            .contains("content search"));
        assert_eq!(repo.count_contents().unwrap(), 1);
    }
}
