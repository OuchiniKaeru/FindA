# 性能テストと目標

## 測定項目

| 項目 | 目標 |
|---|---|
| インデックス検索 | 100ms 以内 |
| GUI 初期表示 | 200ms 以内 |
| DB 接続後の初期化 | 500ms 以内 |
| 大量ファイル | 300 万件規模を検証 |
| 差分更新 | 変更対象のみ処理 |

## 測定条件の例

- OS: Windows 11 / Linux
- CPU: 測定環境を明記（例: 8 コア）
- DB: SQLite（WAL、bundled SQLite、FTS5 trigram 有効）
- データ件数: 10 万 / 50 万 / 100 万 / 300 万
- 検索語: 部分一致（`report`）、完全一致（`report.pdf$`）、拡張子（`pdf`）

## 計測方法

CLI の `elapsed_ms` は SearchEngine が計測した検索時間（検証・モード選択を含む）。
初回インデックス時間は `index build` の `reports[].elapsed_ms`、
差分更新は `index update` の同フィールドを使用する。

```bash
finda index build --json
finda search "report" --json
finda index update --json
finda stats --json
```

GUI 初期表示は開発者ツールの Performance パネルで計測する。
検索入力のデバウンスは既定 200ms（設定で変更可能）。

## 最適化の指針

- 走査は jwalk / Rayon の並列数を設定で調整する。
- DB 登録はトランザクション付き UPSERT でバッチ処理する。
- 部分一致は FTS5 trigram を使用し、非対応環境では LIKE にフォールバックする。
- 差分更新はシグネチャ比較により未変更ファイルの再登録を避ける。
- 結果は `limit` / `offset` でページングし、大量結果の一度の取得を防ぐ。

## 現状

実装時点では自動ベンチマークスクリプトは同梱していない。
上記コマンドと外部の計測ツール（`hyperfine` 等）で測定してください。
