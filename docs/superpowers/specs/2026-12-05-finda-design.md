# FindA 2.0 実装設計（2026-12-05）

## 概要

ユーザー提供の `実装仕様書.md` を要件・設計の根拠とする。Rust Workspace に検索エンジン・ストレージ・OS 抽象・CLI を配置し、Tauri GUI と Agent Skill は共通の検索エンジンを利用する。GUI/CLI/Skills/将来の MCP で検索ロジックを重複実装しない。

## アーキテクチャと依存方向

```text
finda-core (共通モデル, Query Parser, SearchEngine, Scanner, Watcher)
    ↑ dependency         ↑ dependency
finda-storage        finda-platform
(SQLite Repository)   (paths, open operations)
    ↑                    ↑
finda-cli ───────── src-tauri (Tauri 2, 独立ワークスペース)
    ↑
skills/finda-search (CLI を呼び出すだけ)
```

- `finda-core` は `IndexSource` トレイトを定義し、SQLite 実装 (`finda-storage`) に依存しない。
- `finda-storage` が `finda-core` のモデルに依存して `IndexSource` を実装する。
- `finda-cli` / `src-tauri` が `SearchEngine` と `SqliteIndexSource` を結線する。
- `src-tauri` はルート Workspace から除外し、CLI のビルドに Tauri 依存が入らないようにする。

## 検索

- `SearchRequest { query, mode, root, extension, file_type, case_sensitive, limit, offset }` をバリデーション。
- `SearchResponse { query, mode, total, elapsed_ms, results, schema_version? }`。
- Index モード: 完全一致/前方一致/拡張子/パスは B-tree、部分一致は FTS5 trigram。trigram が利用できない環境では `LIKE` フォールバックに自動切り替え。
- Live モード: jwalk で指定ルートのみ並列走査（内容検索は行わない）。
- Auto モード: ルートが登録済みなら Index、未登録なら Live。インデックス障害時は Live を提案。
- 結果件数は `limit` で抑制、`offset` でページング。パスは絶対パス。

## インデックスと監視

- SQLite（rusqlite・bundled SQLite・WAL）。保存先: Windows `%LOCALAPPDATA%\FindA`、Linux `~/.local/share/finda`。
- テーブル: `files`, `roots`, `settings`, `scan_history`, 検索用インデックス。
- 初回スキャンは jwalk 並列走査 + バッチ UPSERT。差分更新はパス・サイズ・更新日時で判定（ハッシュは使わない）。
- notify で Create/Modify/Remove/Rename を捉え、200〜500ms でデバウンス・重複排除して DB 反映。定期整合性チェック（初期値 24h）を設定で管理。
- 監視は単一プロセスに集約し、多重起動をロックファイルで防止。CLI と GUI は同じ DB を WAL で共有。

## CLI

- clap で `search`, `info`, `verify`, `index build|update|rebuild|status`, `root list|add|remove`, `watch start|stop|status`, `stats`, `version` を実装。
- JSON は全コマンドで `{ schema_version, success, command, data, error }` に統一。stdout は JSON のみ、ログは stderr。
- 終了コード: 0 正常 / 1 一般 / 2 引数 / 3 DB / 4 アクセス / 5 インデックス未作成 / 6 検索キャンセル。0件は正常。

## Agent Skills / GUI / テスト / ドキュメント

- `skills/finda-search/`: SKILL.md + references 5件 + `scripts/search_files.py`（引数配列で CLI 実行、必須依存にしない）。
- `src-tauri/`: Tauri 2 + 素の HTML/CSS/TypeScript。検索・設定・インデックス管理画面、デバウンスとリクエストキャンセルを実装。
- `tests/`: 検索・インデックス・監視・CLI の結合テストを `tempfile` と `CARGO_BIN_EXE_finda` で実装。
- `docs/`: architecture / cli / skill / benchmark / installation。

## エラー処理

`FindAError`（thiserror）を共通化し、CLI 層で JSON エラーコードと終了コードへ変換する。アクセス拒否ファイルはスキップ、SQL はパラメータバインド、検索は読み取り専用、任意コマンド実行機能は作らない。

## 検証

- `cargo test --workspace` と CLI 実実行（JSON/終了コード/0件/日本語パス）。
- GUI は `cargo check` を保証 targets とし、`tauri build` は WebView2 / フロントエンド環境に依存するため可能範囲で検証して結果を報告する。

## 対象外（初期バージョン）

ファイル内容検索、Tantivy、サイズ/日付の CLI 絞り込み、MCP サーバー本体（将来拡張として設計のみ）。
