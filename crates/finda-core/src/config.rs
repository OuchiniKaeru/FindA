use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::errors::{FindAError, Result};

/// 設定ファイル（config.toml）の内容。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    /// インデックス対象フォルダ（絶対パス）。
    pub roots: Vec<String>,
    /// 除外フォルダ名（完全一致）。
    pub exclude_folders: Vec<String>,
    /// 除外パターン（wildcard: `*` / `?`）。
    pub exclude_patterns: Vec<String>,
    /// 隠しファイルを走査対象にするか。
    pub include_hidden: bool,
    /// 起動時の自動監視。
    pub auto_watch: bool,
    /// 定期整合性確認の間隔（時間）。0 で無効。
    pub periodic_integrity_check_hours: u64,
    /// スキャン並列数。0 は自動。
    pub scan_parallelism: usize,
    /// 起動時にインデックス更新を自動実行するか。
    pub run_on_startup: bool,
    /// トレイ常駐。
    pub tray_icon: bool,
    /// 監視イベントの集約時間（ミリ秒）。
    pub watch_debounce_ms: u64,
    /// 検索のデフォルト最大件数。
    pub default_limit: usize,
    /// GUI 検索入力のデバウンス（ミリ秒）。
    pub search_debounce_ms: u64,
    /// 内容検索の有効化（明示的なオプトイン）。
    pub content_search_enabled: bool,
    /// 内容を読み取るファイルの最大サイズ（バイト）。
    pub content_max_file_bytes: u64,
    /// 内容検索対象の拡張子。
    pub content_extensions: Vec<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            roots: Vec::new(),
            exclude_folders: vec![
                "node_modules".to_string(),
                ".git".to_string(),
                "target".to_string(),
                "$Recycle.Bin".to_string(),
                "System Volume Information".to_string(),
            ],
            exclude_patterns: Vec::new(),
            include_hidden: false,
            auto_watch: true,
            periodic_integrity_check_hours: 24,
            scan_parallelism: 0,
            run_on_startup: false,
            tray_icon: true,
            watch_debounce_ms: 300,
            default_limit: 100,
            search_debounce_ms: 200,
            content_search_enabled: false,
            content_max_file_bytes: 2 * 1024 * 1024,
            content_extensions: vec![
                "txt", "md", "markdown", "rs", "py", "js", "jsx", "ts", "tsx", "json", "toml",
                "yaml", "yml", "csv", "log", "ini", "xml", "html", "htm", "css", "sql", "sh",
                "ps1", "bat", "cmd", "java", "c", "h", "cpp", "hpp", "go", "rb", "php", "kt",
                "swift", "r", "lua", "scala", "conf", "properties", "mdx", "vue", "svelte",
            ]
            .into_iter()
            .map(str::to_string)
            .collect(),
        }
    }
}

impl AppConfig {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(path).map_err(FindAError::Io)?;
        toml::from_str(&text)
            .map_err(|e| FindAError::Config(format!("failed to parse {}: {e}", path.display())))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(FindAError::Io)?;
        }
        let text = toml::to_string_pretty(self)
            .map_err(|e| FindAError::Config(format!("failed to serialize config: {e}")))?;
        std::fs::write(path, text).map_err(FindAError::Io)
    }

    /// パスが除外設定に該当するかを判定する。
    pub fn is_excluded(&self, path: &Path) -> bool {
        for component in path.components() {
            let name = component.as_os_str().to_string_lossy();
            if self.exclude_folders.iter().any(|ex| ex.eq_ignore_ascii_case(&name)) {
                return true;
            }
        }
        let value = path.to_string_lossy().replace('\\', "/");
        self.exclude_patterns
            .iter()
            .any(|pattern| wildcard_match(pattern, &value))
    }
}

/// `*` と `?` に対応した単純なワイルドカード一致（大文字小文字を区別しない）。
pub fn wildcard_match(pattern: &str, value: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let v: Vec<char> = value.to_lowercase().chars().collect();
    let (mut pi, mut vi) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut match_after_star = 0usize;

    while vi < v.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == v[vi]) {
            pi += 1;
            vi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            match_after_star = vi;
        } else if let Some(s) = star {
            pi = s + 1;
            match_after_star += 1;
            vi = match_after_star;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_basic() {
        assert!(wildcard_match("*.tmp", "a/TEMP.TMP"));
        assert!(wildcard_match("*cache*", "D:/app/CacheData"));
        assert!(!wildcard_match("*.tmp", "a/temp.txt"));
    }

    #[test]
    fn config_roundtrip() {
        let mut config = AppConfig::default();
        config.roots.push("D:/Docs".to_string());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        config.save(&path).unwrap();
        let loaded = AppConfig::load(&path).unwrap();
        assert_eq!(loaded.roots, vec!["D:/Docs".to_string()]);
        assert_eq!(loaded.watch_debounce_ms, 300);
    }
}
