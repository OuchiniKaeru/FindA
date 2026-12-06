//! OS 非依存のデータ保存先・ファイル操作・プロセス管理を提供する。

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use finda_core::errors::{FindAError, Result};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as backend;

#[cfg(not(windows))]
mod linux;
#[cfg(not(windows))]
use linux as backend;

/// FindA のデータディレクトリ構成。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub config_path: PathBuf,
    pub logs_dir: PathBuf,
    pub watch_pid_path: PathBuf,
}

impl AppPaths {
    /// Windows: `%LOCALAPPDATA%\FindA\` / Linux: `~/.local/share/finda/`。
    pub fn discover() -> Self {
        let base = if cfg!(windows) {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .or_else(|| dirs::home_dir().map(|home| home.join("AppData").join("Local")))
                .unwrap_or_else(|| PathBuf::from("."))
        } else {
            dirs::home_dir()
                .map(|home| home.join(".local").join("share"))
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let name = if cfg!(windows) { "FindA" } else { "finda" };
        let data_dir = base.join(name);
        Self {
            db_path: data_dir.join("finda.db"),
            config_path: data_dir.join("config.toml"),
            logs_dir: data_dir.join("logs"),
            watch_pid_path: data_dir.join("watch.pid"),
            data_dir,
        }
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        std::fs::create_dir_all(&self.data_dir).map_err(FindAError::Io)?;
        std::fs::create_dir_all(&self.logs_dir).map_err(FindAError::Io)?;
        Ok(())
    }
}

pub fn app_paths() -> AppPaths {
    AppPaths::discover()
}

/// ファイルを OS の既定アプリで開く。検索エンジンは開いたファイルの内容を読まない。
pub fn open_path(path: &str) -> Result<()> {
    backend::open_path(path)
}

/// ファイルとその親フォルダをエクスプローラ / ファイルマネージャで開く。
pub fn reveal_path(path: &Path) -> Result<()> {
    backend::reveal_path(path)
}

pub fn is_process_running(pid: u32) -> bool {
    backend::is_process_running(pid)
}

pub fn terminate_process(pid: u32) -> Result<()> {
    backend::terminate_process(pid)
}

/// 監視プロセスをデタッチして起動し、PID を返す。
pub fn spawn_detached(executable: &Path, args: &[String]) -> Result<u32> {
    backend::spawn_detached(executable, args)
}

pub fn read_pid(path: &Path) -> Option<u32> {
    std::fs::read_to_string(path)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()
}

/// PID ファイルを排他作成する。既存 PID が生存してい多重起動エラーとする。
pub fn acquire_pid_lock(path: &Path, pid: u32) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(FindAError::Io)?;
    }
    for _ in 0..2 {
        match OpenOptions::new().write(true).create_new(true).open(path) {
            Ok(mut file) => {
                return file
                    .write_all(pid.to_string().as_bytes())
                    .map_err(FindAError::Io);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                match read_pid(path) {
                    Some(existing) if is_process_running(existing) => {
                        return Err(FindAError::Other(format!(
                            "watch process is already running (PID {existing})"
                        )));
                    }
                    _ => {
                        let _ = std::fs::remove_file(path);
                    }
                }
            }
            Err(error) => return Err(FindAError::Io(error)),
        }
    }
    Err(FindAError::Other("failed to acquire watch lock".to_string()))
}

pub fn release_pid_lock(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(FindAError::Io(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_use_expected_layout() {
        let paths = AppPaths::discover();
        assert!(paths.data_dir.ends_with(if cfg!(windows) { "FindA" } else { "finda" }));
        assert_eq!(paths.db_path.file_name().unwrap(), "finda.db");
        assert_eq!(paths.config_path.file_name().unwrap(), "config.toml");
    }

    #[test]
    fn pid_lock_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("watch.pid");
        assert_eq!(read_pid(&path), None);
        acquire_pid_lock(&path, std::process::id()).unwrap();
        assert_eq!(read_pid(&path), Some(std::process::id()));
        release_pid_lock(&path).unwrap();
        assert_eq!(read_pid(&path), None);
    }
}
