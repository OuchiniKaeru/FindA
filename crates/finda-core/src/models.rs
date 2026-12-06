use serde::{Deserialize, Serialize};

use crate::errors::Result;

/// 検索方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchMode {
    Index,
    Live,
    #[default]
    Auto,
}

impl SearchMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            SearchMode::Index => "index",
            SearchMode::Live => "live",
            SearchMode::Auto => "auto",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "index" => Ok(SearchMode::Index),
            "live" => Ok(SearchMode::Live),
            "auto" => Ok(SearchMode::Auto),
            other => Err(crate::errors::FindAError::argument(format!(
                "unknown search mode: {other}"
            ))),
        }
    }
}

impl std::fmt::Display for SearchMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// ファイル種別の絞り込み。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileType {
    File,
    Directory,
    #[default]
    All,
}

impl FileType {
    pub fn as_str(&self) -> &'static str {
        match self {
            FileType::File => "file",
            FileType::Directory => "directory",
            FileType::All => "all",
        }
    }

    pub fn parse(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "file" | "files" => Ok(FileType::File),
            "directory" | "dir" | "folder" => Ok(FileType::Directory),
            "all" | "*" => Ok(FileType::All),
            other => Err(crate::errors::FindAError::argument(format!(
                "unknown file type: {other}"
            ))),
        }
    }
}

impl std::fmt::Display for FileType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// 検索リクエスト（GUI / CLI / 将来の MCP で共通）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchRequest {
    pub query: String,
    pub mode: SearchMode,
    pub root: Option<String>,
    pub extension: Option<String>,
    pub file_type: FileType,
    pub case_sensitive: bool,
    pub limit: usize,
    pub offset: usize,
    /// ファイル名ではなくファイル内容を検索する（既定 false）。
    pub content: bool,
}

impl SearchRequest {
    pub fn new(query: impl Into<String>) -> Self {
        Self {
            query: query.into(),
            mode: SearchMode::Auto,
            root: None,
            extension: None,
            file_type: FileType::All,
            case_sensitive: false,
            limit: 100,
            offset: 0,
            content: false,
        }
    }
}

/// 検索結果 1 件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchResult {
    pub name: String,
    pub path: String,
    #[serde(rename = "type")]
    pub file_type: FileType,
    pub extension: Option<String>,
    pub size: u64,
    pub modified_at: Option<i64>,
    /// 内容検索時に一致箇所の前後を表示（任意フィールド）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snippet: Option<String>,
}

/// 検索レスポンス。JSON の `data` にそのまま格納される。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResponse {
    pub query: String,
    pub mode: String,
    pub total: usize,
    pub elapsed_ms: u64,
    pub results: Vec<SearchResult>,
}

/// DB に登録されたファイル 1 件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRecord {
    pub path: String,
    pub name: String,
    pub parent_path: String,
    pub extension: Option<String>,
    pub is_directory: bool,
    pub size: u64,
    pub modified_at: Option<i64>,
    pub created_at: Option<i64>,
    pub indexed_at: i64,
    pub root_id: i64,
}

/// インデックス対象ルート。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RootInfo {
    pub id: i64,
    pub path: String,
    pub added_at: i64,
}

/// 統計情報。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexStats {
    pub file_count: u64,
    pub directory_count: u64,
    pub root_count: u64,
    pub db_size_bytes: u64,
    pub last_updated_at: Option<i64>,
    pub watch_running: bool,
}

/// 検索方式の詳細（Query Parser の出力）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    All,
    Exact,
    Prefix,
    Contains,
}

/// AND / OR の 1 要素（前方一致・完全一致・部分一致・全件）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryTerm {
    pub needle: String,
    pub match_kind: MatchKind,
}

/// バリデーション済み検索条件。内部 API はこの型のみを受け取る。
#[derive(Debug, Clone)]
pub struct ValidatedQuery {
    /// ユーザーが入力した元の文字列（レスポンスの `query` に利用）。
    pub original: String,
    pub needle: String,
    pub root: Option<String>,
    pub extension: Option<String>,
    pub file_type: FileType,
    pub case_sensitive: bool,
    pub match_kind: MatchKind,
    pub limit: usize,
    pub offset: usize,
    /// 内容検索フラグ。
    pub content: bool,
    /// OR の各枝。各枝は AND で結ばれた term 列（空にならない）。
    pub clauses: Vec<Vec<QueryTerm>>,
}

/// SQLite などのインデックス実装が満たすべきインターフェース。
/// finda-core はこのトレイトのみに依存し、ストレージ実装に依存しない。
pub trait IndexSource: Send + Sync {
    fn search(&self, query: &ValidatedQuery) -> Result<(usize, Vec<SearchResult>)>;
    fn get_by_path(&self, path: &str) -> Result<Option<SearchResult>>;

    fn upsert_files(&self, root_path: &str, files: &[FileRecord]) -> Result<usize>;
    fn remove_missing(&self, root_path: &str, paths: &[String]) -> Result<usize>;
    fn remove_paths(&self, paths: &[String]) -> Result<usize>;
    fn paths_for_root(&self, root_path: &str) -> Result<Vec<String>>;
    /// 差分更新用の (パス, サイズ, 更新日時) 一覧。
    fn signatures_for_root(
        &self,
        root_path: &str,
    ) -> Result<std::collections::HashMap<String, (u64, Option<i64>)>>;

    /// 内容インデックスを更新する。`None` は内容を削除する。
    fn upsert_contents(&self, entries: &[(String, Option<String>)]) -> Result<usize>;
    fn count_contents(&self) -> Result<u64>;

    fn add_root(&self, path: &str) -> Result<i64>;
    fn remove_root(&self, path: &str) -> Result<()>;
    fn list_roots(&self) -> Result<Vec<RootInfo>>;

    fn stats(&self) -> Result<IndexStats>;
    fn record_scan(&self, root_path: &str, file_count: i64, status: &str) -> Result<()>;
    fn last_scan_at(&self) -> Result<Option<i64>>;

    fn set_setting(&self, key: &str, value: &str) -> Result<()>;
    fn get_setting(&self, key: &str) -> Result<Option<String>>;
}
