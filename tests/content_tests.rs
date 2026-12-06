//! 内容検索の結合テスト（Index / Live / AND / OR / スニペット / バイナリ除外）。

use std::sync::Arc;

use finda_core::config::AppConfig;
use finda_core::models::{SearchMode, SearchRequest};
use finda_core::{IndexManager, IndexSource, SearchEngine};
use finda_storage::SqliteRepository;

fn setup(content_enabled: bool) -> (tempfile::TempDir, std::path::PathBuf, AppConfig) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap();
    let mut config = AppConfig::default();
    config.content_search_enabled = content_enabled;
    (dir, root, config)
}

fn content_request(query: &str, mode: SearchMode, root: Option<String>) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        mode,
        root,
        content: true,
        ..SearchRequest::new(query)
    }
}

#[test]
fn content_search_in_index_and_live_mode() {
    let (_dir, root, config) = setup(true);
    std::fs::write(root.join("a.md"), b"alpha beta gamma").unwrap();
    std::fs::write(root.join("b.txt"), b"nothing here").unwrap();

    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let manager = IndexManager::new(source.clone(), Arc::new(config.clone()));
    manager.build_root(&root.to_string_lossy()).unwrap();
    assert_eq!(repo.count_contents().unwrap(), 2);

    let engine = SearchEngine::new(source.clone(), Arc::new(config.clone()));
    let response = engine
        .search(&content_request("beta", SearchMode::Index, None))
        .unwrap();
    assert_eq!(response.total, 1);
    assert_eq!(response.results[0].name, "a.md");
    assert!(response.results[0]
        .snippet
        .as_ref()
        .unwrap()
        .contains("beta"));

    let response = engine
        .search(&content_request(
            "beta",
            SearchMode::Live,
            Some(root.to_string_lossy().into_owned()),
        ))
        .unwrap();
    assert_eq!(response.mode, "live");
    assert_eq!(response.total, 1);
    assert_eq!(response.results[0].name, "a.md");
}

#[test]
fn content_and_or_and_japanese() {
    let (_dir, root, config) = setup(true);
    std::fs::write(root.join("a.md"), "日本語の内容検索テスト".as_bytes()).unwrap();
    std::fs::write(root.join("b.md"), b"alpha beta gamma").unwrap();

    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let engine = SearchEngine::new(source.clone(), Arc::new(config.clone()));
    IndexManager::new(source, Arc::new(config))
        .build_root(&root.to_string_lossy())
        .unwrap();

    let and = engine
        .search(&content_request("alpha AND gamma", SearchMode::Index, None))
        .unwrap();
    assert_eq!(and.total, 1);
    assert_eq!(and.results[0].name, "b.md");

    let or = engine
        .search(&content_request("alpha OR 内容", SearchMode::Index, None))
        .unwrap();
    assert_eq!(or.total, 2);

    let japanese = engine
        .search(&content_request("内容検索", SearchMode::Index, None))
        .unwrap();
    assert_eq!(japanese.total, 1);
    assert_eq!(japanese.results[0].name, "a.md");
}

#[test]
fn skips_binary_and_large_files() {
    let (_dir, root, mut config) = setup(true);
    config.content_max_file_bytes = 16;
    std::fs::write(root.join("small.md"), b"needle").unwrap();
    std::fs::write(root.join("big.md"), vec![b'a'; 1024]).unwrap();
    std::fs::write(root.join("binary.md"), [0u8, 1, 2, 3, b'n']).unwrap();

    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let engine = SearchEngine::new(source.clone(), Arc::new(config.clone()));
    IndexManager::new(source, Arc::new(config))
        .build_root(&root.to_string_lossy())
        .unwrap();

    let response = engine
        .search(&content_request("needle", SearchMode::Index, None))
        .unwrap();
    assert_eq!(response.total, 1);
    assert_eq!(response.results[0].name, "small.md");
}

#[test]
fn reports_missing_content_index() {
    let (_dir, root, config) = setup(false);
    std::fs::write(root.join("a.md"), b"alpha").unwrap();
    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let engine = SearchEngine::new(source.clone(), Arc::new(config.clone()));
    IndexManager::new(source, Arc::new(config))
        .build_root(&root.to_string_lossy())
        .unwrap();

    let error = engine
        .search(&content_request("alpha", SearchMode::Index, None))
        .unwrap_err();
    assert_eq!(error.code(), "INDEX_NOT_AVAILABLE");
}
