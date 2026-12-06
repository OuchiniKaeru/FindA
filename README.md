# FindA 2.0

Rust 製の高速ローカルファイル検索エンジン + CLI + Tauri GUI + Agent Skills。

Windows の Everything のような検索速度と操作性を目指し、SQLite インデックス検索と
jwalk によるリアルタイム走査検索の両方に対応します。

## 特徴

- Index / Live / Auto の 3 つの検索モード
- ファイル名・フォルダ名・パス・拡張子・サイズ・更新日時の検索・表示
- AND / OR 検索と、オプトインの UTF-8 テキスト内容検索（`--content`）
- SQLite（WAL + FTS5 trigram、非対応時は LIKE フォールバック）
- notify によるファイル変更の自動反映
- 統一された JSON インターフェース（AI エージェント向け）
- `finda-search` Agent Skill（CLI の使い方をエージェントに教える）
- Tauri 2 によるデスクトップ GUI

## ビルド

```bash
cargo build --workspace
cargo test --workspace
```

GUI は独立クレートです。

```bash
cargo build --manifest-path src-tauri/Cargo.toml
# ビルド済み GUI を起動（開発サーバー不要）
./src-tauri/target/debug/finda-gui.exe
# GUI のビルド（WebView2 / プラットフォーム依存）
cargo tauri build --config src-tauri/tauri.conf.json
```

`frontend/dist/` のアセットが埋め込まれるため、`localhost:5173` は必要ありません。
ホットリロードを使う場合のみ `npm --prefix frontend run dev` と `devUrl` を設定します。

## CLI 使い方

```bash
finda search "report" --json
finda search "report" --mode live --root /home/user --json
finda search "*" --extension pdf --limit 100 --json
finda search "project" --type directory --json
finda info "/path/to/file.md" --json
finda verify "/path/to/file.md" --json
finda index build
finda root add "/home/user/projects"
finda watch start
finda stats --json
finda version --json
```

詳細は `docs/cli.md` を参照してください。

## データ保存先

| OS | パス |
|---|---|
| Windows | `%LOCALAPPDATA%\FindA\` |
| Linux | `~/.local/share/finda/` |

`finda.db`（SQLite）、`config.toml`、`logs/` を格納します。

## Agent Skill

`skills/finda-search/` をエージェントの Skill ディレクトリにコピーして利用します。
Skill 自体に検索処理は含まず、`finda` CLI を呼び出します。

NAMI の例:

```bash
cp -r skills/finda-search ~/.nami/skills/
```

Hermes の例:

```bash
cp -r skills/finda-search ~/.hermes/skills/
```

具体的な配置先は各エージェントのドキュメントに従ってください。

## ライセンス

MIT（LICENSE を参照）
