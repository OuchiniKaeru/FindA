use std::path::Path;

use finda_core::errors::{FindAError, Result};
use finda_core::IndexSource;
use serde_json::json;

use super::AppContext;
use crate::output::json::{human_size, JsonEnvelope};

pub fn run(ctx: &AppContext, path: &str, json: bool) -> Result<()> {
    let normalized = finda_core::normalize_path(path);
    let metadata = std::fs::metadata(&normalized).ok();
    let indexed = ctx.repo.get_by_path(&normalized)?;

    let is_directory = metadata.as_ref().map(|m| m.is_dir()).or_else(|| {
        indexed
            .as_ref()
            .map(|r| r.file_type == finda_core::FileType::Directory)
    });
    let size = metadata
        .as_ref()
        .map(|m| m.len())
        .or_else(|| indexed.as_ref().map(|r| r.size));
    let modified_at = metadata
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .or_else(|| indexed.as_ref().and_then(|r| r.modified_at));
    let exists = metadata.is_some();

    if !exists && indexed.is_none() {
        return Err(FindAError::NotFound(path.to_string()));
    }

    let name = Path::new(&normalized)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| normalized.clone());
    let extension = Path::new(&normalized)
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase());
    let data = json!({
        "path": normalized,
        "name": name,
        "type": if is_directory.unwrap_or(false) { "directory" } else { "file" },
        "extension": extension,
        "size": size.unwrap_or(0),
        "modified_at": modified_at,
        "exists": exists,
        "source": if exists { "filesystem" } else { "index" },
    });

    if json {
        JsonEnvelope::success("info", &data).emit();
    } else {
        println!("path: {}", data["path"]);
        println!("type: {}", data["type"]);
        println!("size: {}", human_size(size.unwrap_or(0)));
        println!("exists: {exists}");
    }
    Ok(())
}
