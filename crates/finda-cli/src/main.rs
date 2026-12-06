//! FindA CLI エントリーポイント。

mod commands;
mod output;

use clap::{Args, Parser, Subcommand};
use finda_core::errors::{FindAError, Result};
use serde_json::json;

use commands::AppContext;
use output::json::{exit_code, JsonEnvelope};

#[derive(Debug, Parser)]
#[command(
    name = "finda",
    about = "Fast local file search engine (index / live / auto)",
    version = finda_core::VERSION
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,

    /// JSON で出力する（stdout には JSON のみ）
    #[arg(long, global = true)]
    pub json: bool,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// ファイル・フォルダを検索する
    Search(SearchArgs),
    /// ファイルのメタデータを取得する
    Info { path: String },
    /// パスの存在を確認する
    Verify { path: String },
    /// インデックスを管理する
    Index {
        #[command(subcommand)]
        action: IndexAction,
    },
    /// 検索対象ルートを管理する
    Root {
        #[command(subcommand)]
        action: RootAction,
    },
    /// ファイル監視を管理する
    Watch {
        #[command(subcommand)]
        action: WatchAction,
    },
    /// 統計情報を表示する
    Stats,
    /// バージョンを表示する
    Version,
}

#[derive(Debug, Args)]
pub struct SearchArgs {
    /// 検索文字列（* で全件、^ で前方一致、$ で完全一致）
    pub query: String,
    /// 検索モード: index / live / auto
    #[arg(long)]
    pub mode: Option<String>,
    /// 検索対象ルート
    #[arg(long)]
    pub root: Option<String>,
    /// 拡張子（例: pdf）
    #[arg(long)]
    pub extension: Option<String>,
    /// ファイル種別: file / directory / all
    #[arg(long = "type", alias = "file-type")]
    pub file_type: Option<String>,
    /// 大文字・小文字を区別する
    #[arg(long)]
    pub case_sensitive: bool,
    /// ファイル名ではなく内容を検索する
    #[arg(long)]
    pub content: bool,
    /// 最大取得件数（1〜10000）
    #[arg(long, default_value_t = 100)]
    pub limit: usize,
    /// ページング位置
    #[arg(long, default_value_t = 0)]
    pub offset: usize,
}

#[derive(Debug, Subcommand)]
pub enum IndexAction {
    /// 初回インデックスを作成する
    Build {
        /// 対象ルート（省略時は登録済み全ルート）
        path: Option<String>,
    },
    /// 差分更新する
    Update,
    /// インデックスを再構築する
    Rebuild,
    /// インデックス状態を表示する
    Status,
}

#[derive(Debug, Subcommand)]
pub enum RootAction {
    /// 登録済みルートを一覧表示する
    List,
    /// ルートを追加する
    Add { path: String },
    /// ルートを削除する
    Remove { path: String },
}

#[derive(Debug, Subcommand)]
pub enum WatchAction {
    /// 監視プロセスを開始する
    Start,
    /// 監視プロセスを停止する
    Stop,
    /// 監視状態を表示する
    Status,
    /// 監視ループ（内部コマンド）
    Run,
}

fn main() {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_ansi(false)
        .try_init();

    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => {
            use clap::error::ErrorKind;
            match error.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = error.print();
                    std::process::exit(0);
                }
                _ => {
                    let wants_json = std::env::args().any(|arg| arg == "--json");
                    if wants_json {
                        JsonEnvelope::failure(
                            &command_name_from_args(),
                            &FindAError::Argument(error.to_string()),
                        )
                        .emit();
                    } else {
                        let _ = error.print();
                    }
                    std::process::exit(2);
                }
            }
        }
    };

    let command_name = command_name(&cli.command);
    let result = execute(&cli);
    if let Err(error) = &result {
        if cli.json {
            JsonEnvelope::failure(&command_name, error).emit();
        } else {
            eprintln!("error: {error}");
        }
    }
    std::process::exit(exit_code(&result));
}

fn execute(cli: &Cli) -> Result<()> {
    let mut ctx = AppContext::load()?;
    match &cli.command {
        Command::Search(args) => {
            commands::search::validate_args(args)?;
            commands::search::run(&ctx, args, cli.json)
        }
        Command::Info { path } => commands::info::run(&ctx, path, cli.json),
        Command::Verify { path } => commands::verify::run(&ctx, path, cli.json),
        Command::Index { action } => commands::index::run(&ctx, action, cli.json),
        Command::Root { action } => commands::root::run(&mut ctx, action, cli.json),
        Command::Watch { action } => commands::watch::run(&mut ctx, action, cli.json),
        Command::Stats => commands::stats::run(&ctx, cli.json),
        Command::Version => {
            let data = json!({
                "version": finda_core::VERSION,
                "schema_version": finda_core::SCHEMA_VERSION,
            });
            if cli.json {
                JsonEnvelope::success("version", &data).emit();
            } else {
                println!("FindA {}", finda_core::VERSION);
            }
            Ok(())
        }
    }
}

/// clap のパースエラー時に、生の引数からコマンド名を推定する。
fn command_name_from_args() -> String {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let commands = ["search", "info", "verify", "index", "root", "watch", "stats", "version"];
    for (index, arg) in args.iter().enumerate() {
        if commands.contains(&arg.as_str()) {
            if matches!(arg.as_str(), "index" | "root" | "watch") {
                if let Some(sub) = args.get(index + 1) {
                    if !sub.starts_with('-') {
                        return format!("{arg} {sub}");
                    }
                }
            }
            return arg.clone();
        }
    }
    "cli".to_string()
}

fn command_name(command: &Command) -> &'static str {
    match command {
        Command::Search(_) => "search",
        Command::Info { .. } => "info",
        Command::Verify { .. } => "verify",
        Command::Index { action } => match action {
            IndexAction::Build { .. } => "index build",
            IndexAction::Update => "index update",
            IndexAction::Rebuild => "index rebuild",
            IndexAction::Status => "index status",
        },
        Command::Root { action } => match action {
            RootAction::List => "root list",
            RootAction::Add { .. } => "root add",
            RootAction::Remove { .. } => "root remove",
        },
        Command::Watch { action } => match action {
            WatchAction::Start => "watch start",
            WatchAction::Stop => "watch stop",
            WatchAction::Status => "watch status",
            WatchAction::Run => "watch run",
        },
        Command::Stats => "stats",
        Command::Version => "version",
    }
}
