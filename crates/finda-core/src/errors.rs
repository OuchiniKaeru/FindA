use thiserror::Error;

/// FindA 全体で共通するエラー型。
#[derive(Debug, Error)]
pub enum FindAError {
    #[error("invalid argument: {0}")]
    Argument(String),

    #[error("configuration error: {0}")]
    Config(String),

    #[error("database error: {0}")]
    Database(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("access denied: {0}")]
    Access(String),

    #[error("index is not available: {0}")]
    IndexNotAvailable(String),

    #[error("search cancelled")]
    SearchCancelled,

    #[error("not found: {0}")]
    NotFound(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, FindAError>;

impl FindAError {
    /// JSON エラー形式の `code` に対応する安定した識別子。
    pub fn code(&self) -> &'static str {
        match self {
            FindAError::Argument(_) => "INVALID_ARGUMENT",
            FindAError::Config(_) => "CONFIG_ERROR",
            FindAError::Database(_) => "DB_ERROR",
            FindAError::Io(_) => "IO_ERROR",
            FindAError::Access(_) => "ACCESS_DENIED",
            FindAError::IndexNotAvailable(_) => "INDEX_NOT_AVAILABLE",
            FindAError::SearchCancelled => "SEARCH_CANCELLED",
            FindAError::NotFound(_) => "NOT_FOUND",
            FindAError::Other(_) => "GENERAL_ERROR",
        }
    }

    /// CLI の終了コード（仕様書 §7.4）。
    pub fn exit_code(&self) -> i32 {
        match self {
            FindAError::Argument(_) => 2,
            FindAError::Database(_) | FindAError::Config(_) => 3,
            FindAError::Access(_) => 4,
            FindAError::IndexNotAvailable(_) => 5,
            FindAError::SearchCancelled => 6,
            FindAError::Io(_) | FindAError::NotFound(_) | FindAError::Other(_) => 1,
        }
    }

    pub fn argument(message: impl Into<String>) -> Self {
        FindAError::Argument(message.into())
    }

    pub fn database(message: impl Into<String>) -> Self {
        FindAError::Database(message.into())
    }
}
