# FindA CLI コマンドリファレンス

対象: FindA CLI 2.0（JSON スキーマ 1.0）。すべてのコマンドに `--json` を付与できる。

## search

```bash
finda search <query> [--mode index|live|auto] [--root PATH] [--extension EXT]
  [--type file|directory|all] [--case-sensitive] [--content]
  [--limit N] [--offset N] --json
```

既定値: `mode=auto`, `type=all`, `limit=100`, `offset=0`, `case_sensitive=false`, `content=false`。
`query` に `*` を指定すると全件。`^word` 前方一致、`word$` 完全一致、それ以外は部分一致。
`A AND B` / `A OR B` で論理検索（AND が OR より優先、演算子は大文字・前後空白）。

`--content` はファイル名ではなく本文を検索する。UTF-8 テキストのみで、
Index モードでは事前に `content_search_enabled = true` の設定と `finda index build` が必要。
Live モードでは DB を使わずその場で読む。結果には `snippet` が入る。

## info

```bash
finda info <path> --json
```

メタデータ（path / name / type / extension / size / modified_at / exists / source）を返す。
ファイルシステム上に存在せずインデックスにのみ存在する場合も `exists: false` で返す。
両方に存在しない場合は `NOT_FOUND` エラー。

## verify

```bash
finda verify <path> --json
```

`data.exists` と `data.is_directory` を返す。存在しない場合も正常な JSON。

## index

```bash
finda index build [PATH] --json
finda index update --json
finda index rebuild --json
finda index status --json
```

`build` にパスを渡すとそのルートのみ登録・走査する。省略時は登録済み全ルート。

## root

```bash
finda root list --json
finda root add <path> --json
finda root remove <path> --json
```

ルートの追加・削除は設定ファイルと DB の両方に反映される。

## watch

```bash
finda watch start --json
finda watch stop --json
finda watch status --json
```

監視は単一プロセスに集約され、多重起動は防止される。`status` は PID と稼働状態を返す。

## stats / version

```bash
finda stats --json
finda version --json
```

`stats` は登録ファイル数、フォルダ数、DB サイズ、ルート数、最終更新、監視状態を返す。
`version` は CLI バージョンとスキーマバージョンを返す。

## 終了コード

| コード | 意味 |
|---|---|
| 0 | 正常（検索結果 0 件も含む） |
| 1 | 一般エラー |
| 2 | 引数エラー |
| 3 | DB エラー |
| 4 | アクセスエラー |
| 5 | インデックス未作成 |
| 6 | 検索キャンセル |
