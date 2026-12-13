# apk-dl

APK 配布元の CLI/MCP クライアント。

取得元は APKPure、F-Droid、Aptoide、および F-Droid 形式のリポジトリです。`--source` で選び、既定は APKPure です。`all` を指定すると主要 3 系統を検索し、取得は APKPure を優先します。

## インストール

```sh
cargo build --release
```

`target/release/apk-dl` が生成されます。Windows では `apk-dl.exe` です。

## クイックスタート

```sh
apk-dl search termux
apk-dl get com.termux --out ./downloads
```

## コマンド

| コマンド | 説明 |
|---|---|
| `search <query>` | アプリを検索する |
| `info <package>` | 詳細を表示する |
| `versions <package>` | 版の一覧を表示する |
| `get <package>...` | APK を保存する。複数指定できる |
| `sources` | 取得元を一覧する |
| `mcp` | MCP サーバーを起動する |
| `version` | バージョンを表示する |
| `help` | ヘルプを表示する |

`info` `versions` `get` は `--version` で版を指定できます。値は versionCode か versionName です。省略すると最新版を使います。存在しない版を指定した場合は、最新版で代替せずエラーにします。

| オプション | 説明 |
|---|---|
| `--source <name>` | `apkpure`（既定）、`fdroid`、`aptoide`、`all`、`izzy`、`archive`、`guardian` |
| `--json` | 結果を JSON で表示する |
| `--limit <n>` | 件数の上限。既定 20 |
| `--version <v>` | 版を versionCode か versionName で指定する |
| `--out <dir>` | 保存先。既定はカレント |
| `-f`, `--force` | F-Droid 索引を取得し直す |
| `--no-verify` | 取得後の照合を行わない |
| `--dry-run` | 取得せず保存先だけ表示する |

取得したファイルは SHA-1 とサイズを照合してから確定します。APKPure は asset の SHA-1 を、F-Droid は SHA-256 を持ちます。照合に失敗したファイルは破棄します。

| 終了コード | 意味 |
|---|---|
| 0 | 成功 |
| 1 | 対象が見つからない。版が無い |
| 2 | 引数かオプションが不正 |
| 3 | 取得の失敗。HTTP 403 と 429 の拒否を含む |
| 4 | 応答を解釈できない |

## 設定・認証

認証は要りません。状態とキャッシュの保存先を `APK_DL_HOME` で上書きできます。

| 環境変数 | 対応フラグ | 用途 |
|---|---|---|
| `APK_DL_HOME` | なし | 状態とキャッシュの保存先を上書きする |
| `APK_DL_TIMEOUT` | なし | 通信の待ち時間を秒で上書きする。既定 60 |
| `APK_DL_PROXY` | なし | プロキシを指定する。未設定なら標準の `HTTPS_PROXY` 系を読む。使えない値なら直接接続に戻る |

既定の保存先です。

| OS | パス |
|---|---|
| Windows | `%APPDATA%\apk-dl\` |
| macOS | `~/Library/Application Support/apk-dl/` |
| Linux | `$XDG_CONFIG_HOME/apk-dl/`。未設定なら `~/.config/apk-dl/` |

APKPure は毎回サーバへ問い合わせます。F-Droid 形式の索引は一度取得したものを保存して再利用し、更新は `-f` で行います。F-Droid の取得は公式を先に試し、失敗したときは索引内の HTTPS ミラーを先頭 3 件まで試します。取得は転送が失敗すると最大 2 回まで再試行し、途中まで書けたファイルは続きから取り直します。

## MCP

`apk-dl mcp` は stdio で JSON-RPC を話します。実装しているメソッドは `initialize`、`tools/list`、`tools/call`、`ping` です。

ツールは `search`、`info`、`versions`、`download`、`sources` の 5 つです。`download` は `package` を受け取り、`source`・`version`・`out` を任意で取ります。

```json
{
  "mcpServers": {
    "apk-dl": {
      "command": "apk-dl",
      "args": ["mcp"]
    }
  }
}
```
