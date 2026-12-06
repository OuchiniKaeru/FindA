//! CLI 各コマンドの実装と、コマンド間で共有するアプリケーションコンテキスト。

pub mod index;
pub mod info;
pub mod root;
pub mod search;
pub mod stats;
pub mod verify;
pub mod watch;

use std::sync::Arc;

use finda_core::config::AppConfig;
use finda_core::errors::Result;
use finda_core::{IndexManager, SearchEngine};
use finda_platform::AppPaths;
use finda_storage::SqliteRepository;

/// 設定・DB・検索エンジンをまとめて保持する。
pub struct AppContext {
    pub paths: AppPaths,
    pub config: Arc<AppConfig>,
    pub repo: Arc<SqliteRepository>,
    pub engine: SearchEngine,
}

impl AppContext {
    pub fn load() -> Result<Self> {
        let paths = finda_platform::app_paths();
        paths.ensure_dirs()?;
        let config = Arc::new(AppConfig::load(&paths.config_path)?);
        let repo = Arc::new(SqliteRepository::open(&paths.db_path)?);
        let source: Arc<dyn finda_core::IndexSource> = repo.clone();
        let engine = SearchEngine::new(source, Arc::clone(&config));
        Ok(Self {
            paths,
            config,
            repo,
            engine,
        })
    }

    pub fn index_manager(&self) -> IndexManager {
        let source: Arc<dyn finda_core::IndexSource> = self.repo.clone();
        IndexManager::new(source, Arc::clone(&self.config))
    }

    pub fn save_config(&self) -> Result<()> {
        self.config.save(&self.paths.config_path)
    }

    /// DB に登録されたルートを設定ファイルへ同期する。
    pub fn sync_roots_from_db(&mut self) -> Result<()> {
        use finda_core::IndexSource;
        let mut roots: Vec<String> = self
            .repo
            .list_roots()?
            .into_iter()
            .map(|root| root.path)
            .collect();
        // 設定ファイルにだけ存在するルートは DB にも登録する。
        if roots.is_empty() {
            for root in &self.config.roots {
                self.repo.add_root(&finda_core::normalize_path(root))?;
            }
            roots = self
                .repo
                .list_roots()?
                .into_iter()
                .map(|root| root.path)
                .collect();
        } else {
            for root in &self.config.roots {
                let normalized = finda_core::normalize_path(root);
                if !roots.iter().any(|existing| finda_core::normalize_path(existing) == normalized) {
                    self.repo.add_root(&normalized)?;
                    roots.push(normalized);
                }
            }
        }
        if self.config.roots != roots {
            Arc::make_mut(&mut self.config).roots = roots;
            self.save_config()?;
        }
        Ok(())
    }
}
