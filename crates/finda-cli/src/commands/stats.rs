use finda_core::{IndexSource, Result};
use serde_json::json;

use super::AppContext;
use crate::output::json::{human_size, JsonEnvelope};

pub fn run(ctx: &AppContext, json: bool) -> Result<()> {
    let mut stats = ctx.repo.stats()?;
    let pid = finda_platform::read_pid(&ctx.paths.watch_pid_path);
    stats.watch_running = pid.is_some_and(finda_platform::is_process_running);

    let mut data = serde_json::to_value(&stats).unwrap_or(json!({}));
    data["watch_pid"] = json!(pid);
    data["fts_trigram"] = json!(ctx.repo.is_fts_trigram_available());

    if json {
        JsonEnvelope::success("stats", &data).emit();
    } else {
        println!("files: {}", stats.file_count);
        println!("directories: {}", stats.directory_count);
        println!("roots: {}", stats.root_count);
        println!("db size: {}", human_size(stats.db_size_bytes));
        println!("watch: {}", if stats.watch_running { "running" } else { "stopped" });
    }
    Ok(())
}
