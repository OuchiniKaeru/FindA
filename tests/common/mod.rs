//! 結合テスト用の共通ヘルパー（Task 9 で拡充）。

use std::path::{Path, PathBuf};

use finda_core::{FileRecord, SearchResult};

/// テスト用の一時ルートにサンプルファイル/フォルダを作成する。
pub fn sample_tree(root: &Path) {
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(root.join("empty_dir")).unwrap();
    write_file(&root.join("report.pdf"), b"pdf");
    write_file(&root.join("spec.md"), b"spec");
    write_file(&root.join("sub").join("config.toml"), b"config");
    write_file(&root.join("sub").join("report.xlsx"), b"xlsx");
    write_file(&root.join("日本 語.txt"), b"jp");
}

pub fn write_file(path: &Path, contents: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

pub fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

pub fn find_result<'a>(results: &'a [SearchResult], name: &str) -> Option<&'a SearchResult> {
    results.iter().find(|r| r.name == name)
}

pub fn record(path: &Path, name: &str, is_directory: bool, root_id: i64) -> FileRecord {
    FileRecord {
        path: path_string(path),
        name: name.to_string(),
        parent_path: path_string(path.parent().unwrap_or(path)),
        extension: Path::new(name).extension().map(|e| e.to_string_lossy().into_owned()),
        is_directory,
        size: 0,
        modified_at: Some(1_700_000_000),
        created_at: Some(1_700_000_000),
        indexed_at: 1_700_000_000,
        root_id,
    }
}

/// CLI 実行ファイルのパスを解決する。
pub fn cli_path() -> PathBuf {
    let exe = std::env::current_exe().expect("current_exe");
    let mut dir = exe.parent().expect("exe parent").to_path_buf();
    for _ in 0..4 {
        let candidate = if cfg!(windows) {
            dir.join("finda.exe")
        } else {
            dir.join("finda")
        };
        if candidate.exists() {
            return candidate;
        }
        if let Some(parent) = dir.parent() {
            dir = parent.to_path_buf();
        }
    }
    panic!("finda binary not found (run cargo build --workspace first)");
}
