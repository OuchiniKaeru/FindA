//! Windows 固有のファイル操作・プロセス操作。

use std::path::Path;
use std::process::Command;

use finda_core::errors::{FindAError, Result};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub fn open_path(path: &str) -> Result<()> {
    Command::new("explorer.exe")
        .arg(path)
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(())
}

pub fn reveal_path(path: &Path) -> Result<()> {
    Command::new("explorer.exe")
        .arg(format!("/select,{}", path.to_string_lossy()))
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(())
}

pub fn is_process_running(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .map(|output| {
            let needle = pid.to_string();
            String::from_utf8_lossy(&output.stdout)
                .lines()
                .any(|line| line.split_whitespace().any(|token| token == needle))
        })
        .unwrap_or(false)
}

pub fn terminate_process(pid: u32) -> Result<()> {
    let status = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(FindAError::Io)?;
    if status.success() {
        Ok(())
    } else {
        Err(FindAError::Other(format!("failed to stop process {pid}")))
    }
}

pub fn spawn_detached(executable: &Path, args: &[String]) -> Result<u32> {
    use std::os::windows::process::CommandExt;
    let child = Command::new(executable)
        .args(args)
        .creation_flags(DETACHED_PROCESS | CREATE_NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(child.id())
}
