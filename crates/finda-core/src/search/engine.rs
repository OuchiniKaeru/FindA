//! CLI / GUI が共有する検索エンジン。モード選択と結果の正規化を担当する。

use std::sync::Arc;
use std::time::Instant;

use tracing::warn;

use crate::config::AppConfig;
use crate::errors::{FindAError, Result};
use crate::models::{IndexSource, SearchMode, SearchRequest, SearchResponse};
use crate::scanner::live_search;
use crate::search::validate;

/// 検索エンジン。`IndexSource` と設定を共有して CLI / GUI から利用する。
pub struct SearchEngine {
    source: Arc<dyn IndexSource>,
    config: Arc<AppConfig>,
}

impl std::fmt::Debug for SearchEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SearchEngine").finish_non_exhaustive()
    }
}

impl SearchEngine {
    pub fn new(source: Arc<dyn IndexSource>, config: Arc<AppConfig>) -> Self {
        Self { source, config }
    }

    pub fn source(&self) -> &dyn IndexSource {
        self.source.as_ref()
    }

    pub fn config(&self) -> &AppConfig {
        self.config.as_ref()
    }

    /// リクエストを検証し、選択したモードで検索を実行する。
    pub fn search(&self, request: &SearchRequest) -> Result<SearchResponse> {
        let started = Instant::now();
        let query = validate(request)?;
        let roots = self.source.list_roots()?;
        let has_roots = !roots.is_empty();

        let mode = match request.mode {
            SearchMode::Index => {
                if !has_roots {
                    return Err(FindAError::IndexNotAvailable(
                        "no index has been built; run `finda index build` first".to_string(),
                    ));
                }
                SearchMode::Index
            }
            SearchMode::Live => {
                if query.root.is_none() {
                    return Err(FindAError::argument("live mode requires --root"));
                }
                SearchMode::Live
            }
            SearchMode::Auto => match &query.root {
                Some(root) if is_registered(root, &roots) => SearchMode::Index,
                Some(_) => SearchMode::Live,
                None if has_roots => SearchMode::Index,
                None => {
                    return Err(FindAError::IndexNotAvailable(
                        "no search root is registered; specify --root for live mode".to_string(),
                    ));
                }
            },
        };

        if query.content && mode == SearchMode::Index && self.source.count_contents()? == 0 {
            return Err(FindAError::IndexNotAvailable(
                "content index is empty; run `finda index build` with content search enabled"
                    .to_string(),
            ));
        }

        let (total, results) = match mode {
            SearchMode::Index => match self.source.search(&query) {
                Ok(result) => result,
                Err(error) if request.mode == SearchMode::Auto => {
                    warn!("index search failed ({error}); falling back to live mode");
                    match &query.root {
                        Some(root) => {
                            let live = live_search(
                                std::path::Path::new(root),
                                &query,
                                self.config.as_ref(),
                            )?;
                            return Ok(SearchResponse {
                                query: request.query.clone(),
                                mode: SearchMode::Live.as_str().to_string(),
                                total: live.total,
                                elapsed_ms: started.elapsed().as_millis() as u64,
                                results: live.results,
                            });
                        }
                        None => return Err(error),
                    }
                }
                Err(error) => return Err(error),
            },
            SearchMode::Live => {
                let root = query.root.as_ref().expect("live mode root validated");
                let live =
                    live_search(std::path::Path::new(root), &query, self.config.as_ref())?;
                return Ok(SearchResponse {
                    query: request.query.clone(),
                    mode: SearchMode::Live.as_str().to_string(),
                    total: live.total,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                    results: live.results,
                });
            }
            SearchMode::Auto => unreachable!("auto mode is resolved above"),
        };

        Ok(SearchResponse {
            query: request.query.clone(),
            mode: mode.as_str().to_string(),
            total,
            elapsed_ms: started.elapsed().as_millis() as u64,
            results,
        })
    }
}

/// 指定ルートが登録済みか（登録ルート自身またはその配下なら登録済みとみなす）。
fn is_registered(root: &str, roots: &[crate::models::RootInfo]) -> bool {
    let normalized = crate::normalize_path(root);
    roots.iter().any(|info| {
        normalized == info.path
            || normalized
                .strip_prefix(&info.path)
                .is_some_and(|rest| rest.starts_with(|c| c == '/' || c == '\\'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{
        FileType, IndexStats, RootInfo, SearchResult, ValidatedQuery,
    };
    use std::sync::Mutex;

    #[derive(Default)]
    struct MockSource {
        roots: Vec<RootInfo>,
        calls: Mutex<usize>,
    }

    impl IndexSource for MockSource {
        fn search(&self, _: &ValidatedQuery) -> Result<(usize, Vec<SearchResult>)> {
            *self.calls.lock().unwrap() += 1;
            Ok((1, vec![SearchResult {
                name: "report.pdf".to_string(),
                path: "C:/data/report.pdf".to_string(),
                file_type: FileType::File,
                extension: Some("pdf".to_string()),
                size: 10,
                modified_at: None,
                snippet: None,
            }]))
        }
        fn get_by_path(&self, _: &str) -> Result<Option<SearchResult>> {
            Ok(None)
        }
        fn upsert_files(&self, _: &str, _: &[crate::models::FileRecord]) -> Result<usize> {
            Ok(0)
        }
        fn remove_missing(&self, _: &str, _: &[String]) -> Result<usize> {
            Ok(0)
        }
        fn remove_paths(&self, _: &[String]) -> Result<usize> {
            Ok(0)
        }
        fn paths_for_root(&self, _: &str) -> Result<Vec<String>> {
            Ok(Vec::new())
        }
        fn signatures_for_root(
            &self,
            _: &str,
        ) -> Result<std::collections::HashMap<String, (u64, Option<i64>)>> {
            Ok(std::collections::HashMap::new())
        }
        fn upsert_contents(&self, _: &[(String, Option<String>)]) -> Result<usize> {
            Ok(0)
        }
        fn count_contents(&self) -> Result<u64> {
            Ok(0)
        }
        fn add_root(&self, _: &str) -> Result<i64> {
            Ok(1)
        }
        fn remove_root(&self, _: &str) -> Result<()> {
            Ok(())
        }
        fn list_roots(&self) -> Result<Vec<RootInfo>> {
            Ok(self.roots.clone())
        }
        fn stats(&self) -> Result<IndexStats> {
            Ok(IndexStats {
                file_count: 0,
                directory_count: 0,
                root_count: self.roots.len() as u64,
                db_size_bytes: 0,
                last_updated_at: None,
                watch_running: false,
            })
        }
        fn record_scan(&self, _: &str, _: i64, _: &str) -> Result<()> {
            Ok(())
        }
        fn last_scan_at(&self) -> Result<Option<i64>> {
            Ok(None)
        }
        fn set_setting(&self, _: &str, _: &str) -> Result<()> {
            Ok(())
        }
        fn get_setting(&self, _: &str) -> Result<Option<String>> {
            Ok(None)
        }
    }

    #[test]
    fn auto_uses_index_for_registered_root() {
        let source = Arc::new(MockSource {
            roots: vec![RootInfo {
                id: 1,
                path: crate::normalize_path("C:/data"),
                added_at: 0,
            }],
            ..Default::default()
        });
        let engine = SearchEngine::new(source.clone(), Arc::new(AppConfig::default()));
        let request = SearchRequest {
            root: Some("C:/data".to_string()),
            ..SearchRequest::new("report")
        };
        let response = engine.search(&request).unwrap();
        assert_eq!(response.mode, "index");
        assert_eq!(response.total, 1);
        assert_eq!(*source.calls.lock().unwrap(), 1);
    }

    #[test]
    fn index_mode_reports_missing_index() {
        let engine = SearchEngine::new(
            Arc::new(MockSource::default()),
            Arc::new(AppConfig::default()),
        );
        let error = engine.search(&SearchRequest::new("report")).unwrap_err();
        assert_eq!(error.code(), "INDEX_NOT_AVAILABLE");
    }

    #[test]
    fn live_mode_requires_root() {
        let engine = SearchEngine::new(
            Arc::new(MockSource::default()),
            Arc::new(AppConfig::default()),
        );
        let request = SearchRequest {
            mode: SearchMode::Live,
            ..SearchRequest::new("report")
        };
        assert_eq!(engine.search(&request).unwrap_err().code(), "INVALID_ARGUMENT");
    }

    #[test]
    fn auto_uses_live_for_unregistered_root() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("report.txt"), b"data").unwrap();
        let engine = SearchEngine::new(
            Arc::new(MockSource::default()),
            Arc::new(AppConfig::default()),
        );
        let request = SearchRequest {
            root: Some(dir.path().to_string_lossy().into_owned()),
            ..SearchRequest::new("report")
        };
        let response = engine.search(&request).unwrap();
        assert_eq!(response.mode, "live");
        assert_eq!(response.results[0].name, "report.txt");
    }
}
