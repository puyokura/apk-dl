# CHANGELOG

## 0.1.1

### 変更点

- 取得元を APKPure、F-Droid、Aptoide、および F-Droid 形式のリポジトリへ広げました。
- `--source all` は主要 3 系統を検索し、取得は APKPure を優先します。
- MCP の `download` が複数パッケージを受け付けます。
- 入力が閉じたとき、走行中のツール呼び出しが応答を書き終えるまで待つようにしました。
- `get` は応答をメモリに載せず、保存先へ流し込みます。

### 新機能

- Aptoide 取得元を追加しました。`--source aptoide`。
- IzzyOnDroid、F-Droid Archive、Guardian Project を追加しました。`--source izzy`、`archive`、`guardian`。
- 複数パッケージの一括取得。`apk-dl get a b`、MCP は `packages` を受け取ります。
- F-Droid は公式が失敗したとき、索引内の HTTPS ミラーを先頭 3 件まで試します。
- 転送失敗の再試行と、途中ファイルの Range 再開。
- MD5 による照合。SHA-1 と SHA-256 を持たない取得元で使います。
- `APK_DL_TIMEOUT`、`APK_DL_PROXY`、`HTTPS_PROXY` 系の環境変数に対応しました。

### 注意点

- Aptoide は版指定の取得に対応しません。最新以外を指定するとエラーになります。
- 照合は取得元ごとに異なります。APKPure は SHA-1、F-Droid は SHA-256、Aptoide は MD5 です。
- 配布物は Linux x86_64 と Windows x86_64 のみです。macOS のバイナリは含みません。
- プロキシの値が使えない形式の場合は、直接接続になります。
