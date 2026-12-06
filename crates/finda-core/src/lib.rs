//! FindA の共通検索エンジン。CLI / GUI / 将来の MCP から共通利用される。

pub mod config;
pub mod content;
pub mod errors;
pub mod index;
pub mod models;
pub mod scanner;
pub mod search;
pub mod watcher;

pub use errors::{FindAError, Result};
pub use models::{
    FileRecord, FileType, IndexSource, IndexStats, RootInfo, SearchMode, SearchRequest,
    SearchResponse, SearchResult,
};
pub use index::{BuildReport, IndexManager, IndexStatus};
pub use search::{MatchKind, SearchEngine, ValidatedQuery};
pub use watcher::WatchService;

/// バージョン情報（CLI / Skill の整合性確認に利用）。
pub const VERSION: &str = "2.0.0";

/// JSON スキーマのバージョン。破壊的変更時のみ更新する。
pub const SCHEMA_VERSION: &str = "1.0";

/// UNIX epoch からのミリ秒（DB のタイムスタンプ統一用）。
pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// パスを絶対パスに正規化する（存在確認は行わない）。
pub fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    let path = std::path::Path::new(trimmed);
    let absolute = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    absolute.to_string_lossy().into_owned()
}
