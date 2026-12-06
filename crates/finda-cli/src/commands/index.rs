use finda_core::errors::{FindAError, Result};
use serde_json::json;

use super::AppContext;
use crate::output::json::JsonEnvelope;
use crate::IndexAction;

pub fn run(ctx: &AppContext, action: &IndexAction, json: bool) -> Result<()> {
    match action {
        IndexAction::Build { path } => {
            if let Some(path) = path {
                let report = ctx.index_manager().build_root(path)?;
                emit_reports("index build", &[report], json)
            } else {
                let reports = ctx.index_manager().build_all()?;
                if reports.is_empty() {
                    return Err(FindAError::IndexNotAvailable(
                        "no roots configured; run `finda root add <path>` first".to_string(),
                    ));
                }
                emit_reports("index build", &reports, json)
            }
        }
        IndexAction::Update => {
            let reports = ctx.index_manager().update()?;
            emit_reports("index update", &reports, json)
        }
        IndexAction::Rebuild => {
            let reports = ctx.index_manager().rebuild()?;
            emit_reports("index rebuild", &reports, json)
        }
        IndexAction::Status => {
            let status = ctx.index_manager().status()?;
            let data = json!({
                "stats": status.stats,
                "roots": status.roots,
                "last_scan_at": status.last_scan_at,
            });
            if json {
                JsonEnvelope::success("index status", &data).emit();
            } else {
                println!(
                    "files: {}  directories: {}  roots: {}",
                    status.stats.file_count, status.stats.directory_count, status.stats.root_count
                );
                println!("last scan: {:?}", status.last_scan_at);
                for root in &status.roots {
                    println!("root: {}", root.path);
                }
            }
            Ok(())
        }
    }
}

fn emit_reports(
    command: &str,
    reports: &[finda_core::BuildReport],
    json: bool,
) -> Result<()> {
    if json {
        JsonEnvelope::success(command, json!({ "reports": reports })).emit();
    } else {
        for report in reports {
            println!(
                "{}: {} scanned, {} added, {} updated, {} removed, {} ms",
                report.root,
                report.scanned,
                report.added,
                report.updated,
                report.removed,
                report.elapsed_ms
            );
        }
        if reports.is_empty() {
            println!("no roots to process");
        }
    }
    Ok(())
}
