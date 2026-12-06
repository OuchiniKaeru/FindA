use std::time::Duration;

use finda_core::errors::{FindAError, Result};
use finda_core::{IndexSource, WatchService};
use serde_json::json;

use super::AppContext;
use crate::output::json::JsonEnvelope;
use crate::WatchAction;

pub fn run(ctx: &mut AppContext, action: &WatchAction, json: bool) -> Result<()> {
    match action {
        WatchAction::Start => {
            ctx.sync_roots_from_db()?;
            if ctx.config.roots.is_empty() {
                return Err(FindAError::argument(
                    "no roots configured; run `finda root add <path>` first",
                ));
            }
            let executable = std::env::current_exe()?;
            let args = vec!["watch".to_string(), "run".to_string()];
            let pid = finda_platform::spawn_detached(&executable, &args)?;
            finda_platform::acquire_pid_lock(&ctx.paths.watch_pid_path, pid)?;
            let data = json!({ "started": true, "pid": pid });
            if json {
                JsonEnvelope::success("watch start", &data).emit();
            } else {
                println!("watch started (PID {pid})");
            }
            Ok(())
        }
        WatchAction::Stop => {
            let pid = finda_platform::read_pid(&ctx.paths.watch_pid_path);
            if let Some(pid) = pid {
                if finda_platform::is_process_running(pid) {
                    finda_platform::terminate_process(pid)?;
                }
            }
            ctx.repo.set_setting("watch_running", "false")?;
            finda_platform::release_pid_lock(&ctx.paths.watch_pid_path)?;
            let data = json!({ "stopped": true, "pid": pid });
            if json {
                JsonEnvelope::success("watch stop", &data).emit();
            } else {
                println!("watch stopped");
            }
            Ok(())
        }
        WatchAction::Status => {
            let mut pid = finda_platform::read_pid(&ctx.paths.watch_pid_path);
            if pid.is_some_and(|pid| !finda_platform::is_process_running(pid)) {
                // 古い PID ファイルは破棄する
                finda_platform::release_pid_lock(&ctx.paths.watch_pid_path)?;
                pid = None;
            }
            let running = pid.is_some();
            let data = json!({
                "running": running,
                "pid": pid,
                "roots": ctx.config.roots,
            });
            if json {
                JsonEnvelope::success("watch status", &data).emit();
            } else {
                println!("watch: {}", if running { "running" } else { "stopped" });
            }
            Ok(())
        }
        WatchAction::Run => {
            let service = WatchService::start(ctx.repo.clone(), ctx.config.clone())?;
            loop {
                std::thread::sleep(Duration::from_millis(500));
                let still_enabled = ctx
                    .repo
                    .get_setting("watch_running")?
                    .as_deref()
                    == Some("true");
                if !still_enabled || finda_platform::read_pid(&ctx.paths.watch_pid_path).is_none() {
                    break;
                }
            }
            service.stop()
        }
    }
}
