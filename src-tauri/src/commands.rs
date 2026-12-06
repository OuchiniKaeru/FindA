//! Tauri フロントエンドから呼び出すコマンド。finda-core の API を薄くラップする。

use std::sync::Arc;

use finda_core::models::{FileType, RootInfo, SearchMode, SearchRequest, SearchResponse};
use finda_core::{IndexManager, IndexSource};
use finda_storage::SqliteRepository;
use serde_json::{json, Value};
use tauri::State;

use crate::AppState;

type CmdResult<T> = std::result::Result<T, String>;

#[tauri::command]
pub fn search(
    query: String,
    mode: Option<String>,
    root: Option<String>,
    extension: Option<String>,
    file_type: Option<String>,
    content: Option<bool>,
    limit: Option<usize>,
    state: State<'_, AppState>,
) -> CmdResult<SearchResponse> {
    let request = SearchRequest {
        query,
        mode: SearchMode::parse(mode.as_deref().unwrap_or("auto")).map_err(|e| e.to_string())?,
        root,
        extension,
        file_type: FileType::parse(file_type.as_deref().unwrap_or("all"))
            .map_err(|e| e.to_string())?,
        case_sensitive: false,
        content: content.unwrap_or(false),
        limit: limit.unwrap_or(100).clamp(1, 10_000),
        offset: 0,
    };
    state.engine.search(&request).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_stats(state: State<'_, AppState>) -> CmdResult<Value> {
    let stats = state.repo.stats().map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(stats).unwrap_or(json!({})))
}

#[tauri::command]
pub fn list_roots(state: State<'_, AppState>) -> CmdResult<Vec<RootInfo>> {
    state.repo.list_roots().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn add_root(path: String, state: State<'_, AppState>) -> CmdResult<Vec<RootInfo>> {
    let normalized = finda_core::normalize_path(&path);
    state.repo.add_root(&normalized).map_err(|e| e.to_string())?;
    let mut config = (*state.config).clone();
    if !config.roots.iter().any(|root| finda_core::normalize_path(root) == normalized) {
        config.roots.push(normalized);
    }
    config
        .save(&state.paths.config_path)
        .map_err(|e| e.to_string())?;
    state.repo.list_roots().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn remove_root(path: String, state: State<'_, AppState>) -> CmdResult<Vec<RootInfo>> {
    let normalized = finda_core::normalize_path(&path);
    state.repo.remove_root(&normalized).map_err(|e| e.to_string())?;
    let mut config = (*state.config).clone();
    config.roots.retain(|root| finda_core::normalize_path(root) != normalized);
    config
        .save(&state.paths.config_path)
        .map_err(|e| e.to_string())?;
    state.repo.list_roots().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn build_index(state: State<'_, AppState>) -> CmdResult<Value> {
    let source: Arc<dyn IndexSource> = state.repo.clone();
    let manager = IndexManager::new(source, state.config.clone());
    let reports = manager.build_all().map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(reports).unwrap_or(json!([])))
}

#[tauri::command]
pub fn update_index(state: State<'_, AppState>) -> CmdResult<Value> {
    let source: Arc<dyn IndexSource> = state.repo.clone();
    let manager = IndexManager::new(source, state.config.clone());
    let reports = manager.update().map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(reports).unwrap_or(json!([])))
}

#[tauri::command]
pub fn rebuild_index(state: State<'_, AppState>) -> CmdResult<Value> {
    let source: Arc<dyn IndexSource> = state.repo.clone();
    let manager = IndexManager::new(source, state.config.clone());
    let reports = manager.rebuild().map_err(|e| e.to_string())?;
    Ok(serde_json::to_value(reports).unwrap_or(json!([])))
}

#[tauri::command]
pub fn verify_path(path: String) -> CmdResult<bool> {
    Ok(std::path::Path::new(&path).exists())
}

#[tauri::command]
pub fn open_path(path: String) -> CmdResult<()> {
    finda_platform::open_path(&path).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_path(path: String) -> CmdResult<()> {
    finda_platform::reveal_path(std::path::Path::new(&path)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> CmdResult<Value> {
    // 保存済みの設定を毎回読み直す（メモリ上の起動時スナップショットを返さない）。
    let config = finda_core::config::AppConfig::load(&state.paths.config_path)
        .unwrap_or_else(|_| (*state.config).clone());
    Ok(serde_json::to_value(config).unwrap_or(json!({})))
}

#[tauri::command]
pub fn save_config(value: Value, state: State<'_, AppState>) -> CmdResult<()> {
    let mut config: finda_core::config::AppConfig =
        serde_json::from_value(value).map_err(|e| e.to_string())?;
    let roots = apply_config_roots(state.repo.as_ref(), &config.roots)?;
    config.roots = roots;
    config
        .save(&state.paths.config_path)
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// UI で編集したルートを DB にも反映し、正規化済みのルート一覧を返す。
pub(crate) fn apply_config_roots(
    repo: &SqliteRepository,
    roots: &[String],
) -> CmdResult<Vec<String>> {
    let desired: Vec<String> = roots
        .iter()
        .map(|root| finda_core::normalize_path(root))
        .filter(|root| !root.is_empty())
        .collect();
    let current: Vec<String> = repo
        .list_roots()
        .map_err(|e| e.to_string())?
        .into_iter()
        .map(|root| root.path)
        .collect();

    for root in &desired {
        if !current.contains(root) {
            repo.add_root(root).map_err(|e| e.to_string())?;
        }
    }
    for root in &current {
        if !desired.contains(root) {
            repo.remove_root(root).map_err(|e| e.to_string())?;
        }
    }
    Ok(desired)
}

/// 検索エンジンが利用する DataSource を明示するための補助（将来の MCP でも共有）。
#[allow(dead_code)]
pub fn shared_source(state: &AppState) -> Arc<dyn IndexSource> {
    state.repo.clone()
}
