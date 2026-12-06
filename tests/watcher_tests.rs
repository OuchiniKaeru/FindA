//! §15.2 ファイル監視テスト（追加・変更・削除の自動反映）。

use std::sync::Arc;
use std::time::{Duration, Instant};

use finda_core::config::AppConfig;
use finda_core::{IndexSource, WatchService};
use finda_storage::SqliteRepository;
use finda_tests::{path_string, write_file};

fn wait_for<F: Fn() -> bool>(predicate: F, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if predicate() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    predicate()
}

#[test]
fn watcher_applies_create_modify_and_remove() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap();
    let repo = Arc::new(SqliteRepository::open_in_memory().unwrap());
    repo.add_root(&path_string(&root)).unwrap();

    let config = Arc::new(AppConfig {
        roots: vec![path_string(&root)],
        watch_debounce_ms: 100,
        periodic_integrity_check_hours: 0,
        ..AppConfig::default()
    });
    let service = WatchService::start(repo.clone(), config).unwrap();

    let file = root.join("watched.txt");
    write_file(&file, b"first");
    let created = wait_for(
        || repo.get_by_path(&path_string(&file)).unwrap().is_some(),
        Duration::from_secs(5),
    );
    assert!(created, "created file was not indexed");

    write_file(&file, b"second-longer-content");
    let modified = wait_for(
        || repo.get_by_path(&path_string(&file)).unwrap().map(|r| r.size) == Some(21),
        Duration::from_secs(5),
    );
    assert!(modified, "modified size was not reflected");

    std::fs::remove_file(&file).unwrap();
    let removed = wait_for(
        || repo.get_by_path(&path_string(&file)).unwrap().is_none(),
        Duration::from_secs(5),
    );
    assert!(removed, "deleted file was not removed");

    service.stop().unwrap();
    assert_eq!(repo.get_setting("watch_running").unwrap().as_deref(), Some("false"));
}
