use std::sync::Arc;

use finda_core::errors::{FindAError, Result};
use finda_core::IndexSource;
use serde_json::json;

use super::AppContext;
use crate::output::json::JsonEnvelope;
use crate::RootAction;

pub fn run(ctx: &mut AppContext, action: &RootAction, json: bool) -> Result<()> {
    match action {
        RootAction::List => {
            let roots = ctx.repo.list_roots()?;
            if json {
                JsonEnvelope::success("root list", json!({ "roots": roots })).emit();
            } else if roots.is_empty() {
                println!("no roots registered");
            } else {
                for root in &roots {
                    println!("{}", root.path);
                }
            }
            Ok(())
        }
        RootAction::Add { path } => {
            let normalized = finda_core::normalize_path(path);
            let path_buf = std::path::Path::new(&normalized);
            if !path_buf.exists() || !path_buf.is_dir() {
                return Err(FindAError::Argument(format!(
                    "root must be an existing directory: {path}"
                )));
            }
            ctx.repo.add_root(&normalized)?;
            let config = Arc::make_mut(&mut ctx.config);
            if !config.roots.iter().any(|root| finda_core::normalize_path(root) == normalized) {
                config.roots.push(normalized.clone());
            }
            ctx.save_config()?;
            if json {
                JsonEnvelope::success("root add", json!({ "path": normalized })).emit();
            } else {
                println!("added root: {normalized}");
            }
            Ok(())
        }
        RootAction::Remove { path } => {
            let normalized = finda_core::normalize_path(path);
            ctx.repo.remove_root(&normalized)?;
            let config = Arc::make_mut(&mut ctx.config);
            config.roots.retain(|root| finda_core::normalize_path(root) != normalized);
            ctx.save_config()?;
            if json {
                JsonEnvelope::success("root remove", json!({ "path": normalized })).emit();
            } else {
                println!("removed root: {normalized}");
            }
            Ok(())
        }
    }
}
