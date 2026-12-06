# トラブルシューティング

## CLI が見つからない

`finda version --json` が失敗する場合:

1. PATH に `finda.exe` / `finda` があるか確認する。
2. 環境変数 `FINDA_CLI` に実行ファイルの絶対パスを設定する（補助スクリプトが利用）。
3. `cargo build --workspace` でビルドする。

## インデックスが未作成

`INDEX_NOT_AVAILABLE` が返る場合:

```bash
finda root add "<対象フォルダ>" --json
finda index build --json
finda index status --json
```

または `--mode live --root <path>` でインデックスなしに検索する。

## 内容検索が使えない / `INDEX_NOT_AVAILABLE`

`--content` を付けたときに内容インデックスが空だとエラーになります。

1. `config.toml`（Windows: `%LOCALAPPDATA%\FindA\`, Linux: `~/.local/share/finda/`）で
   `content_search_enabled = true` を設定する。
2. `finda index build --json` を実行して本文を索引に登録する。
3. すぐに最新状態を確認したい場合は
   `finda search "<語>" --content --mode live --root "<対象>" --json` を使う。

内容検索は UTF-8 テキストのみ。NUL を含むバイナリと `content_max_file_bytes`（既定 2MB）を
超えるファイルは索引されない。PDF / Office は対象外。

## 検索結果が 0 件

- 検索語を短くする（部分一致にする）。
- `--extension` / `--type` / `--root` を外す。
- `*` で全件表示して対象の名前を確認する。
- 隠しファイルや除外フォルダ（node_modules 等）が対象外なことを確認する。

## 権限エラー

`ACCESS_DENIED` が返る場合は検索範囲を狭める。FindA はユーザー権限で動作し、
管理者権限を必要としない。アクセス拒否されたファイルは走査時にスキップされる。

## 古い結果が返る

インデックスが更新されていない可能性がある。`finda index update --json` を実行するか、
`--mode live --root <path>` で最新状態を確認する。古い検索結果を現在の存在として扱わない。

## JSON が壊れて見える

- stdout には JSON 1 オブジェクトのみ、ログは stderr に出力される。
- `schema_version` を確認し、対応する CLI バージョン（2.0 以上）を使う。
- パスに日本語や空白が含まれても CLI は引数配列で受け取るため問題ない。
