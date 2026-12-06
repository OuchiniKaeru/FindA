//! §15.1 検索テスト（部分一致・完全一致・前方一致・拡張子・フォルダ・大小文字・除外・パス・ページング・Live）。

use std::sync::Arc;

use finda_core::config::AppConfig;
use finda_core::models::{FileType, SearchMode, SearchRequest};
use finda_core::{IndexManager, IndexSource, SearchEngine};
use finda_storage::SqliteRepository;
use finda_tests::{path_string, sample_tree, write_file};

fn setup() -> (tempfile::TempDir, Arc<SqliteRepository>, SearchEngine) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    sample_tree(&root);
    let repo = Arc::new(SqliteRepository::open(&dir.path().join("finda.db")).unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let config = Arc::new(AppConfig::default());
    let manager = IndexManager::new(source.clone(), config.clone());
    manager.build_root(&path_string(&root)).unwrap();
    let engine = SearchEngine::new(source, config);
    (dir, repo, engine)
}

fn request(query: &str, mode: SearchMode, root: Option<String>) -> SearchRequest {
    SearchRequest {
        query: query.to_string(),
        mode,
        root,
        ..SearchRequest::new(query)
    }
}

#[test]
fn partial_exact_prefix_and_extension() {
    let (_dir, _repo, engine) = setup();
    assert_eq!(engine.search(&request("report", SearchMode::Index, None)).unwrap().total, 2);
    assert_eq!(engine.search(&request("report.pdf$", SearchMode::Index, None)).unwrap().total, 1);
    assert_eq!(engine.search(&request("^rep", SearchMode::Index, None)).unwrap().total, 2);

    let mut ext = request("*", SearchMode::Index, None);
    ext.extension = Some("PDF".to_string());
    let response = engine.search(&ext).unwrap();
    assert_eq!(response.total, 1);
    assert_eq!(response.results[0].name, "report.pdf");
}

#[test]
fn directory_and_case_sensitivity() {
    let (dir, _repo, engine) = setup();
    let mut dirs = request("sub", SearchMode::Index, None);
    dirs.file_type = FileType::Directory;
    let response = engine.search(&dirs).unwrap();
    assert_eq!(response.total, 1);
    assert_eq!(response.results[0].file_type, FileType::Directory);

    write_file(&dir.path().join("root").join("Report.TXT"), b"case");
    let mut case = request("report", SearchMode::Index, None);
    case.case_sensitive = true;
    // 大小文字を区別すると "Report.TXT" は "report" に一致しない
    assert_eq!(engine.search(&case).unwrap().total, 2);
}

#[test]
fn excludes_and_paging() {
    let (dir, _repo, engine) = setup();
    let root = dir.path().join("root");
    write_file(&root.join("node_modules").join("secret.txt"), b"hidden");

    // 除外フォルダはインデックスに含まれない
    assert_eq!(engine.search(&request("secret", SearchMode::Index, None)).unwrap().total, 0);

    let mut paged = request("*", SearchMode::Index, None);
    paged.limit = 1;
    paged.offset = 1;
    let response = engine.search(&paged).unwrap();
    assert_eq!(response.results.len(), 1);
    assert!(response.total > 1);
}

#[test]
fn and_or_queries_in_index_and_live_modes() {
    let (_dir, _repo, engine) = setup();

    let and = engine
        .search(&request("report AND pdf", SearchMode::Index, None))
        .unwrap();
    assert_eq!(and.total, 1);
    assert_eq!(and.results[0].name, "report.pdf");

    let or = engine
        .search(&request("report OR config", SearchMode::Index, None))
        .unwrap();
    assert_eq!(or.total, 3);
    let names: Vec<&str> = or.results.iter().map(|r| r.name.as_str()).collect();
    assert!(names.contains(&"report.pdf"));
    assert!(names.contains(&"report.xlsx"));
    assert!(names.contains(&"config.toml"));

    // AND は OR より優先: (report AND pdf) OR config
    let mixed = engine
        .search(&request("report AND pdf OR config", SearchMode::Index, None))
        .unwrap();
    assert_eq!(mixed.total, 2);

    // Live モードでも同じ構文が使える
    let dir = tempfile::tempdir().unwrap();
    let live_root = dir.path().join("live");
    sample_tree(&live_root);
    let empty_repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = empty_repo;
    let live_engine = SearchEngine::new(source, Arc::new(AppConfig::default()));
    let response = live_engine
        .search(&request(
            "report AND pdf",
            SearchMode::Auto,
            Some(path_string(&live_root)),
        ))
        .unwrap();
    assert_eq!(response.mode, "live");
    assert_eq!(response.total, 1);
}

#[test]
fn live_mode_auto_detect_and_japanese_path() {
    let (dir, _repo, _engine) = setup();
    let root = dir.path().join("unregistered");
    sample_tree(&root);
    let config = Arc::new(AppConfig::default());
    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    let source: Arc<dyn IndexSource> = repo;
    let engine = SearchEngine::new(source, config);
    let response = engine
        .search(&request("日本", SearchMode::Auto, Some(path_string(&root))))
        .unwrap();
    assert_eq!(response.mode, "live");
    assert_eq!(response.results[0].name, "日本 語.txt");
}
