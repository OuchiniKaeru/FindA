# FindA アーキテクチャ

## 構成

```text
finda-core    共通モデル / Query Parser / SearchEngine / Scanner / IndexManager / Watcher
finda-storage SQLite（rusqlite, WAL, FTS5 trigram + LIKE フォールバック）
finda-platform データ保存先 / ファイルを開く / プロセス管理（Windows / Linux）
finda-cli     clap による全コマンド / 統一 JSON 出力 / 終了コード
src-tauri     Tauri 2 GUI（finda-core を直接利用）
frontend      HTML / CSS / TypeScript
skills        finda-search（CLI の使い方を AI に教える）
tests         検索・インデックス・監視・CLI の結合テスト
```

## 依存方向

`finda-core` は `IndexSource` トレイトのみを持ち、SQLite 実装に依存しない。
`finda-storage` が `IndexSource` を実装し、`finda-cli` / `src-tauri` が
`SearchEngine` と `SqliteRepository` を結線する。循環依存を避けるため、
ストレージを伴う単体テストはルートの `tests/` に置いている。

## データの流れ

```text
GUI / CLI / Skill(→CLI)
        │
        ▼
   SearchEngine（検証・モード選択・計測）
        ├─ Index  → IndexSource(SQLite)
        └─ Live   → jwalk 並列走査
                    │
                    ▼
              SQLite (WAL)
                    ▲
                    │
              notify Watcher（デバウンス・重複排除）
```

## 検索モード

| モード | 内容 |
|---|---|
| Index | SQLite の登録データを検索。完全一致/前方一致/拡張子は B-tree、部分一致は FTS5 trigram（非対応時 LIKE）。 |
| Live | 指定ルートを jwalk で走査。未登録フォルダや最新状態の確認に使用。 |
| Auto | ルートが登録済みなら Index、未登録なら Live。インデックス障害時は Live を提案/フォールバック。 |

`query` の構文: `*` 全件、`^word` 前方一致、`word$` 完全一致、その他部分一致。
検索条件はすべて `validate()` で検証し、SQL はパラメータバインドのみを使用する。

## インデックスと監視

- DB 保存先: Windows `%LOCALAPPDATA%\FindA\` / Linux `~/.local/share/finda/`。
- `files` / `roots` / `settings` / `scan_history` テーブルと検索用インデックス。
- 内容検索はオプトイン（`content_search_enabled`、既定 false）。`file_contents` テーブルに
  本文を保存し、`content_fts`（FTS5 trigram）で検索する。`files.id` に CASCADE で紐づくため、
  ファイル削除時に本文も自動削除される。trigram 非対応時は LIKE にフォールバック。
- テキスト抽出は UTF-8 のみ・サイズ上限（既定 2MB）・NUL 検出によるバイナリ除外。
  `--mode live --content` は DB を使わずその場で読み取る。
- 差分更新は `(path, size, modified_at)` のシグネチャ比較で、変更対象のみ UPSERT。
- notify のイベントは 200〜500ms で集約し、同一パスを重複排除して DB 反映。
- 定期整合性確認（既定 24 時間）で取りこぼしを補完。
- 監視は PID ファイルで多重起動を防止。CLI と GUI は同じ DB を WAL で共有。

## 安全性

検索は読み取り専用。ファイルの自動実行・削除・変更は行わない。
アクセス拒否ファイルはスキップし、CLI に任意コマンド実行機能はない。
AI エージェント向け安全ルールは `skills/finda-search/SKILL.md` に定義している。
