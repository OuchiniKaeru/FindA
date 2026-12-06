//! §15.2 インデックステスト（初回・差分・追加・変更・削除・再構築・状態）。

use std::sync::Arc;

use finda_core::config::AppConfig;
use finda_core::{IndexManager, IndexSource};
use finda_storage::SqliteRepository;
use finda_tests::{path_string, write_file};

fn setup() -> (tempfile::TempDir, std::path::PathBuf, IndexManager, Arc<SqliteRepository>) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    std::fs::create_dir_all(&root).unwrap();
    let repo = Arc::new(SqliteRepository::open(&dir.path().join("finda.db")).unwrap());
    let source: Arc<dyn IndexSource> = repo.clone();
    let manager = IndexManager::new(source, Arc::new(AppConfig::default()));
    (dir, root, manager, repo)
}

#[test]
fn initial_scan_and_status() {
    let (_dir, root, manager, repo) = setup();
    write_file(&root.join("a.txt"), b"a");
    write_file(&root.join("sub").join("b.md"), b"b");
    let root_str = path_string(&root);
    repo.add_root(&root_str).unwrap();

    let report = manager.build_root(&root_str).unwrap();
    assert!(report.scanned >= 3);
    let status = manager.status().unwrap();
    assert_eq!(status.stats.file_count, 2);
    assert_eq!(status.stats.root_count, 1);
    assert!(status.last_scan_at.is_some());
}

#[test]
fn diff_update_adds_changes_and_removes() {
    let (_dir, root, manager, repo) = setup();
    write_file(&root.join("old.txt"), b"old");
    write_file(&root.join("keep.txt"), b"keep");
    let root_str = path_string(&root);
    repo.add_root(&root_str).unwrap();
    manager.build_root(&root_str).unwrap();

    std::fs::remove_file(root.join("old.txt")).unwrap();
    write_file(&root.join("new.txt"), b"new content");
    write_file(&root.join("keep.txt"), b"changed content");

    let report = manager
        .update()
        .unwrap()
        .into_iter()
        .find(|r| r.root == finda_core::normalize_path(&root_str))
        .unwrap();
    assert_eq!(report.added, 1);
    assert_eq!(report.updated, 1);
    assert_eq!(report.removed, 1);
    assert_eq!(manager.status().unwrap().stats.file_count, 2);
    assert!(repo.get_by_path(&path_string(&root.join("new.txt"))).unwrap().is_some());
    assert!(repo.get_by_path(&path_string(&root.join("old.txt"))).unwrap().is_none());
}

#[test]
fn rebuild_restores_index() {
    let (_dir, root, manager, repo) = setup();
    write_file(&root.join("a.txt"), b"a");
    let root_str = path_string(&root);
    repo.add_root(&root_str).unwrap();
    manager.build_root(&root_str).unwrap();
    std::fs::remove_file(root.join("a.txt")).unwrap();
    write_file(&root.join("b.txt"), b"b");
    manager.rebuild().unwrap();
    let status = manager.status().unwrap();
    assert_eq!(status.stats.file_count, 1);
    assert_eq!(status.stats.root_count, 1);
}

#[test]
fn multiple_roots() {
    let (dir, root_a, manager, repo) = setup();
    let root_b = dir.path().join("root_b");
    write_file(&root_a.join("a.txt"), b"a");
    write_file(&root_b.join("b.txt"), b"b");
    repo.add_root(&path_string(&root_a)).unwrap();
    repo.add_root(&path_string(&root_b)).unwrap();
    assert_eq!(manager.build_all().unwrap().len(), 2);
    assert_eq!(manager.status().unwrap().stats.root_count, 2);
    assert_eq!(manager.status().unwrap().stats.file_count, 2);
}
