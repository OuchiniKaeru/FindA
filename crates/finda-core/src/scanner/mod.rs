//! jwalk による並列ファイル走査と Live モード検索。

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use jwalk::WalkDir;

use crate::config::AppConfig;
use crate::errors::{FindAError, Result};
use crate::models::{FileRecord, FileType, MatchKind, QueryTerm, SearchResponse, ValidatedQuery};

fn timestamp(time: SystemTime) -> Option<i64> {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_millis() as i64)
}

/// 指定ルートを走査して FileRecord を収集する。
/// アクセス拒否・メタデータ取得失敗のエントリはスキップする。
pub fn scan_files(root: &Path, config: &AppConfig, root_id: i64) -> Result<Vec<FileRecord>> {
    if !root.exists() {
        return Err(FindAError::Access(format!(
            "root does not exist: {}",
            root.display()
        )));
    }
    if !root.is_dir() {
        return Err(FindAError::argument(format!(
            "root must be a directory: {}",
            root.display()
        )));
    }

    let parallelism = if config.scan_parallelism == 0 {
        jwalk::Parallelism::RayonDefaultPool {
            busy_timeout: std::time::Duration::from_secs(1),
        }
    } else {
        jwalk::Parallelism::RayonNewPool(config.scan_parallelism)
    };
    let filter_config = config.clone();
    let now = crate::now_millis();

    let walker = WalkDir::new(root)
        .follow_links(false)
        .skip_hidden(!config.include_hidden)
        .parallelism(parallelism)
        .process_read_dir(move |_, _, _, children| {
            children.retain(|entry| match entry {
                Ok(entry) => !filter_config.is_excluded(&entry.path()),
                Err(_) => false,
            });
        });

    let mut records = Vec::new();
    for entry in walker.into_iter().filter_map(|entry| entry.ok()) {
        let path: PathBuf = entry.path();
        let file_type = entry.file_type();
        let is_directory = file_type.is_dir();
        if !is_directory && !file_type.is_file() {
            continue;
        }
        let metadata = match entry.metadata() {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let parent_path = path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let extension = if is_directory {
            None
        } else {
            path.extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
        };
        records.push(FileRecord {
            path: path.to_string_lossy().into_owned(),
            name,
            parent_path,
            extension,
            is_directory,
            size: if is_directory { 0 } else { metadata.len() },
            modified_at: metadata.modified().ok().and_then(timestamp),
            created_at: metadata.created().ok().and_then(timestamp),
            indexed_at: now,
            root_id,
        });
    }
    Ok(records)
}

/// 1 つの term がレコードに一致するか。ファイル名とパスの両方を対象にする。
fn term_matches(record: &FileRecord, term: &QueryTerm, case_sensitive: bool) -> bool {
    if term.match_kind == MatchKind::All {
        return true;
    }
    let name = if case_sensitive {
        record.name.clone()
    } else {
        record.name.to_lowercase()
    };
    let path = if case_sensitive {
        record.path.clone()
    } else {
        record.path.to_lowercase()
    };
    match term.match_kind {
        MatchKind::Exact => name == term.needle || path == term.needle,
        MatchKind::Prefix => name.starts_with(&term.needle) || path.starts_with(&term.needle),
        MatchKind::Contains => name.contains(&term.needle) || path.contains(&term.needle),
        MatchKind::All => true,
    }
}

/// ファイル種別・拡張子の絞り込み（内容検索でも共通）。
fn field_filters(record: &FileRecord, query: &ValidatedQuery) -> bool {
    if query.file_type == FileType::File && record.is_directory {
        return false;
    }
    if query.file_type == FileType::Directory && !record.is_directory {
        return false;
    }
    if let Some(ext) = &query.extension {
        match &record.extension {
            Some(actual) if actual.eq_ignore_ascii_case(ext) => {}
            _ => return false,
        }
    }
    true
}

/// query に一致するか判定する。OR の各枝（AND の連続）のいずれかを満たせば一致。
fn matches(record: &FileRecord, query: &ValidatedQuery) -> bool {
    field_filters(record, query)
        && query.clauses.iter().any(|clause| {
            clause
                .iter()
                .all(|term| term_matches(record, term, query.case_sensitive))
        })
}

/// 抽出したテキストに対して AND/OR 条件を適用する。
fn content_matches(content: &str, query: &ValidatedQuery) -> bool {
    let haystack = if query.case_sensitive {
        content.to_string()
    } else {
        content.to_lowercase()
    };
    query.clauses.iter().any(|clause| {
        clause.iter().all(|term| match term.match_kind {
            MatchKind::All => true,
            MatchKind::Exact => haystack == term.needle,
            MatchKind::Prefix => haystack.starts_with(&term.needle),
            MatchKind::Contains => haystack.contains(&term.needle),
        })
    })
}

/// スニペットに表示する語（最初の非全件 term）。
pub fn snippet_needle(query: &ValidatedQuery) -> Option<&str> {
    query
        .clauses
        .iter()
        .flatten()
        .find(|term| term.match_kind != MatchKind::All)
        .map(|term| term.needle.as_str())
}

/// Live モード: 指定ルートを直接走査して検索結果を返す。
pub fn live_search(
    root: &Path,
    query: &ValidatedQuery,
    config: &AppConfig,
) -> Result<SearchResponse> {
    let started = std::time::Instant::now();
    if !root.exists() {
        return Err(FindAError::Access(format!(
            "live mode root does not exist: {}",
            root.display()
        )));
    }
    let records = scan_files(root, config, -1)?;
    let mut found: Vec<(FileRecord, Option<String>)> = if query.content {
        records
            .into_iter()
            .filter(|record| field_filters(record, query))
            .filter_map(|record| {
                let path = Path::new(&record.path);
                if !crate::content::is_text_candidate(path, &config.content_extensions) {
                    return None;
                }
                let text =
                    crate::content::extract_text(path, config.content_max_file_bytes).ok()??;
                if content_matches(&text, query) {
                    Some((record, Some(text)))
                } else {
                    None
                }
            })
            .collect()
    } else {
        records
            .into_iter()
            .filter(|record| matches(record, query))
            .map(|record| (record, None))
            .collect()
    };
    found.sort_by(|a, b| {
        let a_key = a.0.name.to_lowercase();
        let b_key = b.0.name.to_lowercase();
        a_key.cmp(&b_key).then_with(|| a.0.path.cmp(&b.0.path))
    });

    let total = found.len();
    let page: Vec<(FileRecord, Option<String>)> = found
        .into_iter()
        .skip(query.offset)
        .take(query.limit)
        .collect();
    let needle = snippet_needle(query);
    let results = page
        .into_iter()
        .map(|(record, content)| crate::models::SearchResult {
            name: record.name,
            path: record.path,
            file_type: if record.is_directory {
                FileType::Directory
            } else {
                FileType::File
            },
            extension: record.extension,
            size: record.size,
            modified_at: record.modified_at,
            snippet: content.and_then(|text| {
                needle.and_then(|needle| crate::content::make_snippet(&text, needle, 60))
            }),
        })
        .collect();

    Ok(SearchResponse {
        query: query.original.clone(),
        mode: "live".to_string(),
        total,
        elapsed_ms: started.elapsed().as_millis() as u64,
        results,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::SearchRequest;
    use crate::search::validate;

    #[test]
    fn scans_and_filters_live() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("report.pdf"), b"pdf").unwrap();
        std::fs::write(root.join("sub").join("config.toml"), b"cfg").unwrap();

        let records = scan_files(root, &AppConfig::default(), 1).unwrap();
        assert!(records.iter().any(|r| r.name == "report.pdf"));
        assert!(records.iter().any(|r| r.name == "sub" && r.is_directory));

        let request = SearchRequest {
            query: "report".to_string(),
            root: Some(path_string(root)),
            ..SearchRequest::new("report")
        };
        let query = validate(&request).unwrap();
        let response = live_search(root, &query, &AppConfig::default()).unwrap();
        assert_eq!(response.total, 1);
        assert_eq!(response.results[0].name, "report.pdf");
        assert_eq!(response.results[0].extension.as_deref(), Some("pdf"));
    }

    #[test]
    fn excludes_configured_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("node_modules")).unwrap();
        std::fs::write(root.join("node_modules").join("x.js"), b"x").unwrap();
        std::fs::write(root.join("keep.txt"), b"k").unwrap();
        let records = scan_files(root, &AppConfig::default(), 1).unwrap();
        assert!(!records.iter().any(|r| r.name == "x.js"));
        assert!(records.iter().any(|r| r.name == "keep.txt"));
    }

    fn path_string(path: &Path) -> String {
        path.to_string_lossy().into_owned()
    }
}
