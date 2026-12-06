# FindA 2.0 Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 仕様書 `実装仕様書.md` に沿って、Rust 検索エンジン・SQLite インデックス・CLI・Tauri GUI・Agent Skill・テスト・ドキュメントを一式実装する。

**Architecture:** `finda-core` が共通モデルと `IndexSource` トレイトを提供し、`finda-storage` が SQLite Repository として実装する。`finda-cli` と `src-tauri` は共通の `SearchEngine` を結線して利用する。Skill は CLI の呼び出し方法だけを AI に教える。

**Tech Stack:** Rust 1.95, Cargo workspace, clap 4, rusqlite (bundled SQLite), jwalk, notify 8, rayon, tokio, serde/serde_json, toml, tracing, thiserror/anyhow, tempfile, Tauri 2, HTML/CSS/TypeScript, Python 3。

---

## File Structure

```text
Cargo.toml                         workspace root
crates/finda-core/{Cargo.toml,src/lib.rs,src/errors.rs,src/models.rs,
  src/search/{mod.rs,engine.rs,query.rs},src/scanner/mod.rs,src/index/mod.rs,
  src/watcher/mod.rs,src/config.rs}
crates/finda-storage/{Cargo.toml,src/lib.rs,src/database.rs,src/repository.rs,
  src/migrations/{mod.rs,001_initial.sql}}
crates/finda-platform/{Cargo.toml,src/lib.rs,src/windows.rs,src/linux.rs}
crates/finda-cli/{Cargo.toml,src/main.rs,src/commands/{mod.rs,search.rs,info.rs,
  verify.rs,index.rs,root.rs,watch.rs,stats.rs},src/output/json.rs}
src-tauri/{Cargo.toml,build.rs,tauri.conf.json,src/{main.rs,lib.rs,commands.rs},
  icons/}
frontend/{index.html,src/{main.ts,styles.css},package.json,tsconfig.json}
skills/finda-search/{SKILL.md,references/{commands.md,search-options.md,
  json-schema.md,examples.md,troubleshooting.md},scripts/search_files.py}
tests/{search_tests.rs,index_tests.rs,watcher_tests.rs,cli_tests.rs,common/mod.rs}
docs/{architecture.md,cli.md,skill.md,benchmark.md,installation.md}
README.md, LICENSE
```

## 共通インターフェース（タスク間の契約）

```rust
// finda-core::models
pub enum SearchMode { Index, Live, Auto }
pub enum FileType { File, Directory, All }
pub struct SearchRequest { query, mode, root: Option<String>, extension: Option<String>,
  file_type: FileType, case_sensitive: bool, limit: usize, offset: usize }
pub struct SearchResult { name, path, extension: Option<String>, file_type: FileType,
  size: u64, modified_at: Option<i64> }
pub struct SearchResponse { query, mode: String, total: usize, elapsed_ms: u64,
  results: Vec<SearchResult> }
pub struct FileRecord { path, name, parent_path, extension: Option<String>,
  is_directory: bool, size: u64, modified_at: Option<i64>, created_at: Option<i64>,
  indexed_at: i64, root_id: i64 }
pub trait IndexSource {
  fn search(&self, request: &ValidatedQuery) -> Result<(usize, Vec<SearchResult>)>;
  fn upsert_files(&self, root_path: &str, files: &[FileRecord]) -> Result<usize>;
  fn remove_missing(&self, root_path: &str, paths: &[String]) -> Result<usize>;
  fn add_root(&self, path: &str) -> Result<i64>;
  fn remove_root(&self, path: &str) -> Result<()>;
  fn list_roots(&self) -> Result<Vec<RootInfo>>;
  fn stats(&self) -> Result<IndexStats>;
  fn get_by_path(&self, path: &str) -> Result<Option<SearchResult>>;
}
pub struct ValidatedQuery { needle: String, root: Option<String>, extension: Option<String>,
  file_type: FileType, case_sensitive: bool, match_kind: MatchKind,
  limit: usize, offset: usize }
pub enum MatchKind { All, Exact, Prefix, Contains }
```

## Tasks

### Task 1: Workspace と共通基盤
- [ ] ルート `Cargo.toml`（members: 4 crates, exclude: `src-tauri`）、`.gitignore`、`LICENSE`、`README.md` を作成。
- [ ] `finda-core` に `errors.rs`（FindAError: Config/Database/Argument/Access/IndexNotAvailable/SearchCancelled/Io）、`models.rs`、`config.rs` を実装。
- [ ] 検証: `cargo check -p finda-core`。

### Task 2: Query Parser と Live スキャナ
- [ ] `finda-core/src/search/query.rs`: `validate(&SearchRequest) -> Result<ValidatedQuery>`。`query="*"` は全件、空文字は拒否、limit 1..=10000、offset 0..、拡張子の正規化（先頭ドット除去・英小文字化）を実装。
- [ ] `finda-core/src/scanner/mod.rs`: jwalk でルートを走査し、`FileRecord` を生成（メタデータ取得失敗・アクセス拒否はスキップ）。 `scan_live(root, &ValidatedQuery) -> Result<SearchResponse>` を実装。
- [ ] 検証: `cargo test -p finda-core` にクエリバリデーションの単体テストを追加。

### Task 3: SQLite ストレージ
- [ ] `finda-storage/src/migrations/001_initial.sql`: `files`, `roots`, `settings`, `scan_history`, インデックス（B-tree + FTS5 trigram は実行時に生成）を作成。
- [ ] `database.rs`: WAL 有効化、`busy_timeout`、マイグレーション実行、FTS5 trigram 対応確認とフォールバック。
- [ ] `repository.rs`: `IndexSource` 実装。完全一致/前方一致/部分一致/拡張子/パス検索、UPSERT、差分削除、ルート管理、統計、パス取得。全 SQL はパラメータバインド。
- [ ] 検証: `cargo test -p finda-storage`（一時 DB で CRUD と検索）。

### Task 4: SearchEngine / Auto モード
- [ ] `finda-core/src/search/engine.rs`: `SearchEngine::new(source)` と `search(&SearchRequest) -> Result<SearchResponse>`。Auto は `list_roots()` で該当ルートを判定し Index/Live を選択。インデックス障害時は Live を提案するメッセージをログ/stderr に出す。経過時間を計測。
- [ ] 検証: モック `IndexSource` による単体テスト（Index/Auto/Live の分岐）。

### Task 5: インデックス管理とファイル監視
- [ ] `finda-core/src/index/mod.rs`: `IndexManager`（`build`, `update`, `rebuild`, `status`）。スキャン結果をバッチ UPSERT、完了を `scan_history` に記録。差分はパス・サイズ・更新日時で判定。
- [ ] `finda-core/src/watcher/mod.rs`: notify でイベント受け取り、`HashMap<PathBuf, event_kind>` に蓄積、指定 ms 後に DB 更新。定期整合性確認（既定 24h）。
- [ ] `finda-core/src/config.rs`: TOML 設定（ルート、除外、隠しファイル、監視、並列数、自動実行、トレイ常駐、デバウンス間隔）。
- [ ] 検証: 一時ディレクトリでファイル追加・変更・削除が DB に反映されるテスト。

### Task 6: CLI
- [ ] `finda-cli/src/output/json.rs`: `JsonEnvelope { schema_version, success, command, data, error }` とエラーコード変換、終了コード定義。
- [ ] `finda-cli/src/commands/*.rs`: 全コマンドを clap derive で実装。`--json` 指定時は JSON、未指定はテキスト出力。
- [ ] `main.rs`: ログ初期化（stderr）、引数エラーは終了コード 2、DB エラー 3、アクセス 4、インデックス未作成 5。
- [ ] 検証: `cargo run -p finda-cli -- search "*" --mode live --root <tmp> --json` が正常 JSON を返す。

### Task 7: Agent Skill
- [ ] `skills/finda-search/SKILL.md`（frontmatter + §8.4 の 9 項目 + 安全ルール）。
- [ ] `references/` 5 ファイル（commands / search-options / json-schema / examples / troubleshooting）。
- [ ] `scripts/search_files.py`（argparse + `subprocess.run([...], capture_output=True)` + JSON パース + エラー処理）。
- [ ] 検証: `python skills/finda-search/scripts/search_files.py --help` が成功。CLI がある場合は実際の検索を実行。

### Task 8: Tauri GUI
- [ ] `src-tauri/Cargo.toml`（tauri 2 + tauri-build + tauri-plugin-opener）、`build.rs`、`tauri.conf.json`（frontendDist: `../frontend/dist`）。
- [ ] `src-tauri/src/lib.rs` + `commands.rs`: `search`, `get_stats`, `list_roots`, `add_root`, `rebuild_index`, `open_path`, `reveal_path` コマンド。
- [ ] `frontend/index.html` + `src/main.ts` + `src/styles.css`: 検索欄（200ms デバウンス・古い結果を破棄）、結果テーブル、モード/タイプ/拡張子フィルタ、ソート、パスコピー、ファイルを開く、設定画面、インデックス管理画面。
- [ ] `frontend/package.json` + `tsconfig.json`。`cargo check --manifest-path src-tauri/Cargo.toml` で確認。

### Task 9: テストとドキュメント
- [ ] `tests/common/mod.rs`: 一時ルート + サンプルファイル生成ヘルパー。
- [ ] `tests/search_tests.rs`, `index_tests.rs`, `watcher_tests.rs`, `cli_tests.rs`（§15 のケース）。
- [ ] `docs/{architecture,cli,skill,benchmark,installation}.md`。
- [ ] 検証: `cargo test --workspace` が全 PASS。

### Task 10: 最終検証
- [ ] `cargo build --workspace` 成功。
- [ ] CLI の主要コマンドを実実行し、JSON / 終了コード / 0件 / 日本語・空白パスを確認。
- [ ] `cargo check --manifest-path src-tauri/Cargo.toml` 成功（GUI ビルドは環境依存のため結果を報告）。
- [ ] Python スクリプトと Skill の整合性確認。

## 自レビュー結果

- 要件カバレッジ: §4〜§12 は Task 1〜8、§13 は File Structure、§15 は Task 9、§16 は Task 1〜10 に対応。
- 対象外: 内容検索・Tantivy・MCP 本体・高度な検索機能は仕様通り将来拡張。
- 型整合性: `ValidatedQuery` / `IndexSource` / `SearchResponse` は Task 1 の定義を全タスクで共通利用。
