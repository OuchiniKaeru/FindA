//! 初回スキャン・差分更新・再構築・状態取得。

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;

use crate::config::AppConfig;
use crate::errors::Result;
use crate::models::{FileRecord, IndexSource, IndexStats, RootInfo};
use crate::scanner::scan_files;

/// 1 ルートに対するスキャン結果。
#[derive(Debug, Clone, Serialize)]
pub struct BuildReport {
    pub root: String,
    pub scanned: usize,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub elapsed_ms: u64,
}

/// インデックスの状態。
#[derive(Debug, Clone)]
pub struct IndexStatus {
    pub stats: IndexStats,
    pub roots: Vec<RootInfo>,
    pub last_scan_at: Option<i64>,
}

/// インデックスのライフサイクルを管理する。
pub struct IndexManager {
    source: Arc<dyn IndexSource>,
    config: Arc<AppConfig>,
}

impl IndexManager {
    pub fn new(source: Arc<dyn IndexSource>, config: Arc<AppConfig>) -> Self {
        Self { source, config }
    }

    /// 初回スキャン。既存データがあっても UPSERT で上書きする。
    /// 内容検索が有効なとき、テキスト候補ファイルから本文を抽出する。
    fn collect_contents(&self, files: &[FileRecord]) -> Vec<(String, Option<String>)> {
        if !self.config.content_search_enabled {
            return Vec::new();
        }
        files
            .iter()
            .filter(|file| !file.is_directory)
            .map(|file| {
                let path = Path::new(&file.path);
                let text = if crate::content::is_text_candidate(
                    path,
                    &self.config.content_extensions,
                ) {
                    crate::content::extract_text(path, self.config.content_max_file_bytes)
                        .ok()
                        .flatten()
                } else {
                    None
                };
                (file.path.clone(), text)
            })
            .collect()
    }

    pub fn build_root(&self, root_path: &str) -> Result<BuildReport> {
        let started = Instant::now();
        let normalized = crate::normalize_path(root_path);
        let root_id = self.source.add_root(&normalized)?;
        let files = scan_files(Path::new(&normalized), &self.config, root_id)?;
        let scanned = files.len();
        let paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
        self.source.upsert_files(&normalized, &files)?;
        let contents = self.collect_contents(&files);
        self.source.upsert_contents(&contents)?;
        let removed = self.source.remove_missing(&normalized, &paths)?;
        self.source.record_scan(&normalized, scanned as i64, "built")?;
        Ok(BuildReport {
            root: normalized,
            scanned,
            added: scanned,
            updated: 0,
            removed,
            elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }

    pub fn build_all(&self) -> Result<Vec<BuildReport>> {
        let roots = self.source.list_roots()?;
        let mut reports = Vec::new();
        for root in roots {
            reports.push(self.build_root(&root.path)?);
        }
        Ok(reports)
    }

    /// 差分更新。パス・サイズ・更新日時が変わったファイルのみ DB に反映する。
    pub fn update(&self) -> Result<Vec<BuildReport>> {
        let roots = self.source.list_roots()?;
        let mut reports = Vec::new();
        for root in roots {
            let started = Instant::now();
            let existing = self.source.signatures_for_root(&root.path)?;
            let files = scan_files(Path::new(&root.path), &self.config, root.id)?;
            let mut added = 0usize;
            let mut updated = 0usize;
            let mut changed = Vec::new();
            for file in &files {
                // ディレクトリの更新日時は子ファイルの追加・削除でも変わるため、
                // 既存ディレクトリは差分更新の対象外とする（新規は追加する）。
                if file.is_directory && existing.contains_key(&file.path) {
                    continue;
                }
                let signature = (file.size, file.modified_at);
                match existing.get(&file.path) {
                    None => {
                        added += 1;
                        changed.push(file.clone());
                    }
                    Some(previous) if *previous != signature => {
                        updated += 1;
                        changed.push(file.clone());
                    }
                    Some(_) => {}
                }
            }
            self.source.upsert_files(&root.path, &changed)?;
            let contents = self.collect_contents(&files);
            self.source.upsert_contents(&contents)?;
            let paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
            let removed = self.source.remove_missing(&root.path, &paths)?;
            self.source
                .record_scan(&root.path, changed.len() as i64, "updated")?;
            reports.push(BuildReport {
                root: root.path,
                scanned: files.len(),
                added,
                updated,
                removed,
                elapsed_ms: started.elapsed().as_millis() as u64,
            });
        }
        Ok(reports)
    }

    /// 全ルートを再構築する。
    pub fn rebuild(&self) -> Result<Vec<BuildReport>> {
        let roots = self.source.list_roots()?;
        for root in &roots {
            self.source.remove_root(&root.path)?;
        }
        let mut reports = Vec::new();
        for root in roots {
            reports.push(self.build_root(&root.path)?);
        }
        Ok(reports)
    }

    pub fn status(&self) -> Result<IndexStatus> {
        Ok(IndexStatus {
            stats: self.source.stats()?,
            roots: self.source.list_roots()?,
            last_scan_at: self.source.last_scan_at()?,
        })
    }
}

// ストレージを伴う結合テストはルートの `tests/index_tests.rs` に配置する。
