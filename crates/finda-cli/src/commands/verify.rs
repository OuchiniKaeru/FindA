use finda_core::Result;
use serde_json::json;

use super::AppContext;
use crate::output::json::JsonEnvelope;

/// 存在しない場合も正常な JSON を返す（仕様書 §6.5）。
pub fn run(_ctx: &AppContext, path: &str, json: bool) -> Result<()> {
    let normalized = finda_core::normalize_path(path);
    let metadata = std::fs::metadata(&normalized).ok();
    let data = json!({
        "path": normalized,
        "exists": metadata.is_some(),
        "is_directory": metadata.as_ref().map(|m| m.is_dir()),
    });

    if json {
        JsonEnvelope::success("verify", &data).emit();
    } else {
        println!("{}: {}", data["path"], if data["exists"] == true { "exists" } else { "not found" });
    }
    Ok(())
}
