# FindA CLI リファレンス

## 基本

```bash
finda <command> [options] [--json]
```

`--json` はどの位置でも指定できる（グローバルオプション）。JSON は stdout に 1 オブジェクト、
ログは stderr に出力される。`--help` / `--version` も利用可能。

## コマンド一覧

| コマンド | 機能 |
|---|---|
| `search` | ファイル検索 |
| `info` | ファイル情報取得 |
| `verify` | パス存在確認 |
| `index build [PATH]` | 初回インデックス作成 |
| `index update` | 差分更新 |
| `index rebuild` | 再構築 |
| `index status` | 状態表示 |
| `root list/add/remove` | 検索対象ルート管理 |
| `watch start/stop/status` | ファイル監視 |
| `stats` | 統計情報 |
| `version` | バージョン |

## search

```bash
finda search "report" --json
finda search "report" --mode index --json
finda search "report" --mode live --root "/home/user" --json
finda search "*" --extension pdf --limit 100 --json
finda search "project" --type directory --json
finda search "beta" --content --json
finda search "beta" --content --mode live --root "/home/user/docs" --json
finda search "^config" --case-sensitive --json
finda search "report.pdf$" --json
finda search "report AND pdf" --json
finda search "report OR notes" --json
finda search "^report AND pdf OR config" --json
```

### AND / OR 検索

| 入力 | 意味 |
|---|---|
| `A AND B` | A と B の両方に一致 |
| `A OR B` | A または B に一致 |
| `A AND B OR C` | `(A AND B) OR C`（AND が OR より優先） |

演算子は**大文字**で、前後に空白が必要です。小文字の `and` / `or` は通常の文字列として扱われます。
各 term に `^`（前方一致）/ `$`（完全一致）を付けられます。例: `^report AND config$`。
Index / Live どちらのモードでも同じ構文が使えます。

### 内容検索（`--content`）

`--content` を付けると、検索対象がファイル名・パスから**ファイルの本文**に切り替わります。
AND / OR 構文も本文に対して同じように動作します。結果には `snippet`（一致箇所の前後）が入ります。

```json
{
  "name": "a.md",
  "path": "/home/user/docs/a.md",
  "type": "file",
  "extension": "md",
  "size": 18,
  "snippet": "alpha beta gamma"
}
```

- Index モードは SQLite FTS5 trigram で高速。事前に `config.toml` で
  `content_search_enabled = true` にして `finda index build` を実行する必要があります。
- Live モードは DB を使わずその場でテキストを読みます（最新だが遅い）。
- 内容インデックスが空のときは `INDEX_NOT_AVAILABLE` を返します。
- 対象は UTF-8 テキストのみ。NUL を含むバイナリと `content_max_file_bytes`（既定 2MB）超過は除外します。

| オプション | 既定値 | 説明 |
|---|---|---|
| `--mode` | `auto` | `index` / `live` / `auto` |
| `--root` | なし | 検索対象。Live モードでは必須 |
| `--extension` | なし | 拡張子（ドット不要） |
| `--type` | `all` | `file` / `directory` / `all`（`--file-type` も可） |
| `--case-sensitive` | false | 大文字・小文字を区別 |
| `--content` | false | ファイル名ではなく内容を検索（UTF-8 テキストのみ） |
| `--limit` | 100 | 1〜10000 |
| `--offset` | 0 | ページング |

`query` に `*` で全件、`^word` で前方一致、`word$` で完全一致。結果 0 件は正常終了。

## info / verify

```bash
finda info "/path/to/spec.md" --json
finda verify "/path/to/spec.md" --json
```

`verify` は存在しない場合も `success: true` で `exists: false` を返す。
`info` はファイルシステム上になくインデックスにあれば `exists: false, source: "index"` を返す。

## index / root / watch / stats

```bash
finda root add "/home/user/projects" --json
finda index build --json
finda index status --json
finda index update --json
finda watch start --json
finda watch status --json
finda watch stop --json
finda stats --json
```

監視はデタッチされた単一プロセスで動作し、PID ファイルで多重起動を防止する。

## JSON 形式

```json
{
  "schema_version": "1.0",
  "success": true,
  "command": "search",
  "data": {
    "query": "report", "mode": "index", "total": 2, "elapsed_ms": 3,
    "results": [
      { "name": "report.pdf", "path": "D:/Documents/report.pdf", "type": "file",
        "extension": "pdf", "size": 102400, "modified_at": 1796400000 }
    ]
  },
  "error": null
}
```

エラー時は `data: null`、`error: { code, message }`。

### エラーコードと終了コード

| code | 終了コード | 意味 |
|---|---|---|
| `INVALID_ARGUMENT` | 2 | 引数エラー |
| `DB_ERROR` / `CONFIG_ERROR` | 3 | DB / 設定エラー |
| `ACCESS_DENIED` | 4 | アクセスエラー |
| `INDEX_NOT_AVAILABLE` | 5 | インデックス未作成 |
| `SEARCH_CANCELLED` | 6 | 検索キャンセル |
| `NOT_FOUND` / `IO_ERROR` / `GENERAL_ERROR` | 1 | 一般エラー |

正常終了は 0（検索結果 0 件を含む）。
