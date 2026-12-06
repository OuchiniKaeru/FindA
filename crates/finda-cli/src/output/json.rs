//! 全 CLI コマンドで共通の JSON エンベロープ。stdout には JSON のみを出力する。

use finda_core::errors::FindAError;
use serde::Serialize;
use serde_json::Value;

/// `{ schema_version, success, command, data, error }` の統一形式。
#[derive(Debug, Clone, Serialize)]
pub struct JsonEnvelope {
    pub schema_version: &'static str,
    pub success: bool,
    pub command: String,
    pub data: Option<Value>,
    pub error: Option<JsonError>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JsonError {
    pub code: &'static str,
    pub message: String,
}

impl JsonEnvelope {
    pub fn success(command: &str, data: impl Serialize) -> Self {
        Self {
            schema_version: finda_core::SCHEMA_VERSION,
            success: true,
            command: command.to_string(),
            data: serde_json::to_value(data).ok(),
            error: None,
        }
    }

    pub fn failure(command: &str, error: &FindAError) -> Self {
        Self {
            schema_version: finda_core::SCHEMA_VERSION,
            success: false,
            command: command.to_string(),
            data: None,
            error: Some(JsonError {
                code: error.code(),
                message: error.to_string(),
            }),
        }
    }

    /// 1 コマンドにつき 1 つの JSON オブジェクトを stdout に出力する。
    pub fn emit(&self) {
        match serde_json::to_string(self) {
            Ok(json) => println!("{json}"),
            Err(error) => eprintln!("failed to serialize JSON output: {error}"),
        }
    }
}

/// 結果件数 0 は正常終了。エラーのみ終了コードを返す。
pub fn exit_code(result: &Result<(), FindAError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(error) => error.exit_code(),
    }
}

pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{value:.0} {}", UNITS[unit])
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
