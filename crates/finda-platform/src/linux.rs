//! Linux 固有のファイル操作・プロセス操作。

use std::path::Path;
use std::process::Command;

use finda_core::errors::{FindAError, Result};

pub fn open_path(path: &str) -> Result<()> {
    Command::new("xdg-open")
        .arg(path)
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(())
}

pub fn reveal_path(path: &Path) -> Result<()> {
    let parent = path.parent().unwrap_or(path);
    Command::new("xdg-open")
        .arg(parent)
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(())
}

pub fn is_process_running(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

pub fn terminate_process(pid: u32) -> Result<()> {
    let status = Command::new("kill")
        .args(["-TERM", &pid.to_string()])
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
    use std::os::unix::process::CommandExt;
    let child = Command::new(executable)
        .args(args)
        .process_group(0)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(FindAError::Io)?;
    Ok(child.id())
}
