//! notify による変更検知・デバウンス・重複排除・定期整合性確認。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tracing::warn;

use crate::config::AppConfig;
use crate::errors::{FindAError, Result};
use crate::index::IndexManager;
use crate::models::{FileRecord, IndexSource};

/// バックグラウンド監視サービス。`stop()` で停止を要求できる。
pub struct WatchService {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<Result<()>>>,
}

impl std::fmt::Debug for WatchService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WatchService")
            .field("stopping", &self.stop.load(Ordering::Relaxed))
            .finish()
    }
}

impl WatchService {
    /// 設定済みルートの監視を開始する。
    pub fn start(source: Arc<dyn IndexSource>, config: Arc<AppConfig>) -> Result<Self> {
        if config.roots.is_empty() {
            return Err(FindAError::argument("no watch roots are configured"));
        }
        let (tx, rx) = mpsc::channel::<notify::Result<Event>>();
        let mut watcher = RecommendedWatcher::new(tx, Config::default())
            .map_err(|e| FindAError::Other(format!("failed to create watcher: {e}")))?;
        for root in &config.roots {
            let path = Path::new(root);
            watcher
                .watch(path, RecursiveMode::Recursive)
                .map_err(|e| FindAError::Access(format!("cannot watch {root}: {e}")))?;
        }

        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let source_thread = Arc::clone(&source);
        let config_thread = Arc::clone(&config);
        let handle = std::thread::Builder::new()
            .name("finda-watch".to_string())
            .spawn(move || {
                let _watcher = watcher; // スレッド終了まで監視を維持する
                let debounce = Duration::from_millis(config_thread.watch_debounce_ms.max(50));
                let integrity = Duration::from_secs(
                    config_thread
                        .periodic_integrity_check_hours
                        .saturating_mul(3600),
                );
                let manager = IndexManager::new(Arc::clone(&source_thread), Arc::clone(&config_thread));
                let mut pending: HashMap<PathBuf, ()> = HashMap::new();
                let mut last_integrity = Instant::now();

                loop {
                    match rx.recv_timeout(debounce) {
                        Ok(Ok(event)) => {
                            for path in event.paths {
                                pending.insert(path, ());
                            }
                        }
                        Ok(Err(error)) => warn!("watch event error: {error}"),
                        Err(RecvTimeoutError::Timeout) => {
                            if !pending.is_empty() {
                                flush(&pending, source_thread.as_ref(), &config_thread);
                                pending.clear();
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }

                    if stop_thread.load(Ordering::Relaxed) {
                        break;
                    }
                    if !integrity.is_zero() && last_integrity.elapsed() >= integrity {
                        if let Err(error) = manager.update() {
                            warn!("periodic integrity check failed: {error}");
                        }
                        last_integrity = Instant::now();
                    }
                }
                if !pending.is_empty() {
                    flush(&pending, source_thread.as_ref(), &config_thread);
                }
                let _ = source_thread.set_setting("watch_running", "false");
                Ok(())
            })
            .map_err(FindAError::Io)?;

        source.set_setting("watch_running", "true")?;
        Ok(Self {
            stop,
            handle: Some(handle),
        })
    }

    pub fn is_running(&self) -> bool {
        !self.stop.load(Ordering::Relaxed)
    }

    /// 停止を要求し、スレッドの終了を待つ。
    pub fn stop(mut self) -> Result<()> {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        Ok(())
    }
}

impl Drop for WatchService {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// 同一パスのイベントを HashMap で重複排除し、存在状態から更新種別を判断する。
fn flush(pending: &HashMap<PathBuf, ()>, source: &dyn IndexSource, config: &AppConfig) {
    let mut upserts: Vec<(String, FileRecord)> = Vec::new();
    let mut removals: Vec<String> = Vec::new();
    let now = crate::now_millis();

    for path in pending.keys() {
        let path_string = path.to_string_lossy().into_owned();
        if !path.exists() {
            removals.push(path_string);
            continue;
        }
        let metadata = match std::fs::metadata(path) {
            Ok(metadata) => metadata,
            Err(_) => continue,
        };
        let is_directory = metadata.is_dir();
        let name = match path.file_name() {
            Some(name) => name.to_string_lossy().into_owned(),
            None => continue,
        };
        let parent_path = path
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let root_path = match find_root(path, &config.roots) {
            Some(root) => root,
            None => continue,
        };
        upserts.push((
            root_path,
            FileRecord {
                path: path_string,
                name: name.clone(),
                parent_path,
                extension: if is_directory {
                    None
                } else {
                    Path::new(&name)
                        .extension()
                        .map(|e| e.to_string_lossy().to_ascii_lowercase())
                },
                is_directory,
                size: if is_directory { 0 } else { metadata.len() },
                modified_at: metadata
                    .modified()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64),
                created_at: metadata
                    .created()
                    .ok()
                    .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as i64),
                indexed_at: now,
                root_id: -1,
            },
        ));
    }

    for (root_path, record) in upserts {
        if let Err(error) = source.upsert_files(&root_path, &[record]) {
            warn!("failed to apply watch event: {error}");
        }
    }
    if !removals.is_empty() {
        if let Err(error) = source.remove_paths(&removals) {
            warn!("failed to remove deleted paths: {error}");
        }
    }
}

/// 変更パスに最も長く一致する登録ルートを探す。
fn find_root(path: &Path, roots: &[String]) -> Option<String> {
    let value = path.to_string_lossy().replace('\\', "/");
    roots
        .iter()
        .filter(|root| {
            let normalized = root.replace('\\', "/");
            value == normalized
                || value
                    .strip_prefix(&normalized)
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        .max_by_key(|root| root.len())
        .cloned()
}

// ストレージを伴う結合テストはルートの `tests/watcher_tests.rs` に配置する。
