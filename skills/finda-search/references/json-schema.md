# JSON スキーマ（schema_version 1.0）

## 共通エンベロープ

```json
{
  "schema_version": "1.0",
  "success": true,
  "command": "search",
  "data": {},
  "error": null
}
```

| フィールド | 型 | 説明 |
|---|---|---|
| `schema_version` | string | JSON 形式のバージョン。破壊的変更時のみ更新 |
| `success` | boolean | コマンドが成功したか |
| `command` | string | 実行したコマンド名 |
| `data` | object \| null | 成功時の結果 |
| `error` | object \| null | 失敗時のエラー情報 |

エラー時:

```json
{
  "schema_version": "1.0",
  "success": false,
  "command": "search",
  "data": null,
  "error": { "code": "INDEX_NOT_AVAILABLE", "message": "Index is not available" }
}
```

## search の data

```json
{
  "query": "report",
  "mode": "index",
  "total": 2,
  "elapsed_ms": 3,
  "results": [
    {
      "name": "report.pdf",
      "path": "D:/Documents/report.pdf",
      "type": "file",
      "extension": "pdf",
      "size": 102400,
      "modified_at": 1796400000,
      "snippet": "the quarterly report is ready"
    }
  ]
}
```

`type` は `file` または `directory`。`extension` はディレクトリの場合 `null`。
`snippet` は内容検索（`--content`）のときだけ入る任意フィールドで、一致箇所の前後を表す。
任意フィールドの追加なので `schema_version` は 1.0 のまま（破壊的変更ではない）。
`modified_at` は UNIX ミリ秒（取得できない場合 `null`）。

## verify の data

```json
{ "path": "/path/to/file", "exists": true, "is_directory": false }
```

## info の data

```json
{
  "path": "/path/to/file",
  "name": "file.txt",
  "type": "file",
  "extension": "txt",
  "size": 12,
  "modified_at": 1796400000,
  "exists": true,
  "source": "filesystem"
}
```

`source` は `filesystem` または `index`。

## stats の data

```json
{
  "file_count": 100,
  "directory_count": 20,
  "root_count": 1,
  "db_size_bytes": 86016,
  "last_updated_at": 1796400000,
  "watch_running": false,
  "watch_pid": null,
  "fts_trigram": true
}
```

## エラーコード

| code | 意味 |
|---|---|
| `INVALID_ARGUMENT` | 引数・検索条件が不正 |
| `CONFIG_ERROR` | 設定ファイルの読み取り失敗 |
| `DB_ERROR` | SQLite エラー |
| `IO_ERROR` | ファイル I/O エラー |
| `ACCESS_DENIED` | アクセス拒否 |
| `INDEX_NOT_AVAILABLE` | インデックス未作成 |
| `SEARCH_CANCELLED` | 検索キャンセル |
| `NOT_FOUND` | パスが見つからない |
| `GENERAL_ERROR` | その他 |
