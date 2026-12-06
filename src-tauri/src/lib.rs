//! FindA Tauri アプリ本体。CLI と同じ finda-core を利用する。

pub mod commands;

use std::sync::Arc;

use finda_core::config::AppConfig;
use finda_core::{IndexSource, SearchEngine};
use finda_platform::AppPaths;
use finda_storage::SqliteRepository;
use tauri::Manager;

/// Tauri の状態として共有する検索エンジンとストレージ。
pub struct AppState {
    pub paths: AppPaths,
    pub config: Arc<AppConfig>,
    pub repo: Arc<SqliteRepository>,
    pub engine: SearchEngine,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let paths = finda_platform::app_paths();
            paths.ensure_dirs()?;
            let config = Arc::new(AppConfig::load(&paths.config_path)?);
            let repo = Arc::new(SqliteRepository::open(&paths.db_path)?);
            let source: Arc<dyn IndexSource> = repo.clone();
            let engine = SearchEngine::new(source, Arc::clone(&config));
            app.manage(AppState {
                paths,
                config,
                repo,
                engine,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::get_stats,
            commands::list_roots,
            commands::add_root,
            commands::remove_root,
            commands::build_index,
            commands::update_index,
            commands::rebuild_index,
            commands::verify_path,
            commands::open_path,
            commands::reveal_path,
            commands::get_config,
            commands::save_config,
        ])
        .run(tauri::generate_context!())
        .expect("error while running FindA");
}

#[cfg(test)]
mod tests {
    /// デバッグビルドにも frontend/dist が埋め込まれていることを確認する。
    #[test]
    fn embeds_frontend_assets() {
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        for name in ["index.html", "app.js", "styles.css"] {
            let key = tauri::utils::assets::AssetKey::from(name);
            assert!(context.assets().get(&key).is_some(), "missing asset: {name}");
        }
    }

    /// `window.__TAURI__` が注入されないとフロントエンドの全コマンドが失敗する。
    #[test]
    fn global_tauri_api_is_enabled() {
        let context: tauri::Context<tauri::Wry> = tauri::generate_context!();
        assert!(context.config().app.with_global_tauri);
    }

    /// Settings で入力したルートが保存され、DB にも反映されること。
    #[test]
    fn settings_roots_are_persisted() {
        use finda_core::IndexSource;

        let dir = tempfile::tempdir().unwrap();
        let repo = finda_storage::SqliteRepository::open(&dir.path().join("finda.db")).unwrap();
        let root = dir.path().to_string_lossy().into_owned();

        let saved = crate::commands::apply_config_roots(&repo, &[root.clone()]).unwrap();
        assert_eq!(saved, vec![finda_core::normalize_path(&root)]);
        assert_eq!(repo.list_roots().unwrap().len(), 1);

        let cleared = crate::commands::apply_config_roots(&repo, &[]).unwrap();
        assert!(cleared.is_empty());
        assert!(repo.list_roots().unwrap().is_empty());
    }
}
