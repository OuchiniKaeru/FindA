# インストールとビルド

## 必要なもの

- Rust 1.77 以上（開発環境では 1.95 を使用）
- Windows 11 または Linux
- GUI ビルド時: WebView2 Runtime（Windows）、Node.js / npm（フロントエンド開発時）

## CLI

```bash
cargo build --workspace
cargo test --workspace
```

生成物: `target/debug/finda`（Windows は `target/debug/finda.exe`）。
PATH に追加して `finda version --json` で確認する。

リリースビルド:

```bash
cargo build --release -p finda-cli
```

## GUI

```bash
cargo check --manifest-path src-tauri/Cargo.toml
cargo build --manifest-path src-tauri/Cargo.toml
```

`tauri.conf.json` には `devUrl` を設定していないため、デバッグビルドも
`frontend/dist/` のアセットを埋め込みます。開発サーバーなしで起動できます。

```powershell
& "C:\Users\ooa42\Documents\FindA\src-tauri\target\debug\finda-gui.exe"
```

ホットリロードを使う場合のみ、開発サーバーを別途起動して `devUrl` を設定します。

```bash
npm --prefix frontend install
npm --prefix frontend run dev
# tauri.conf.json の build.devUrl に http://localhost:5173 を設定
```

配布用ビルド（WebView2 / プラットフォームのパッケージングツールが必要）:

```bash
cargo tauri build --config src-tauri/tauri.conf.json
```

TypeScript を変更した場合は `npm --prefix frontend run build` で `dist/` を更新してから
GUI を再ビルドしてください。

## データ保存先

| OS | パス |
|---|---|
| Windows | `%LOCALAPPDATA%\FindA\` |
| Linux | `~/.local/share/finda/` |

`finda.db`（SQLite）、`config.toml`、`logs/` が作成される。
アンインストール時はこのディレクトリを削除する（検索データはすべてここに置かれる）。

## Skill

`skills/finda-search/` をエージェントの Skill ディレクトリへコピーする。
エージェントごとの配置先は `docs/skill.md` を参照。
CLI が PATH にない場合は環境変数 `FINDA_CLI` に実行ファイルを指定する。

## アンインストール

- CLI: 実行ファイルとデータディレクトリを削除。
- GUI: アプリケーションを削除し、必要ならデータディレクトリも削除。
- 監視プロセスが残っていれば `finda watch stop` を実行してから削除する。
