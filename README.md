# apk-dl

APK 配布元の CLI/MCP クライアント。

取得元は F-Droid 公式リポジトリのみです。F-Droid に登録の無いパッケージは取得できません。`search` が空を返す場合、そのパッケージは索引にありません。

APK の URL を別途入手した場合は `apk-dl download <url>` で保存できます。`download` は取得元の索引を使わず、渡された URL をそのまま取得します。照合に使うハッシュが無いため、検証は行いません。

## インストール

```sh
cargo build --release
```

`target/release/apk-dl` が生成されます。Windows では `apk-dl.exe` です。

## クイックスタート

```sh
apk-dl search connectbot
apk-dl get org.connectbot --out ./downloads
```

## コマンド

| コマンド | 説明 |
|---|---|
| `search <query>` | 名前・パッケージ名・概要で検索する |
| `info <package>` | 詳細を表示する |
| `versions <package>` | 版の一覧を表示する |
| `get <package>` | APK を保存する |
| `download <url>` | URL から保存する |
| `sources` | 取得元を一覧する |
| `cache` | キャッシュを表示する。`--clear` で削除する |
| `doctor` | 疎通と保存先を確認する |
| `mcp` | MCP サーバーを起動する |
| `version` | バージョンを表示する |
| `help` | ヘルプを表示する |

`get` は取得元から配布物を解決して保存します。`download` は URL をそのまま取得します。

`get` と `info` は `--version` で版を指定できます。値は versionCode か versionName です。省略すると最新版を使います。

各コマンドのヘルプは `apk-dl help <command>` か `apk-dl <command> --help` で表示します。

| オプション | 説明 |
|---|---|
| `--json` | 結果を JSON で表示する |
| `--limit <n>` | 件数の上限。既定 20 |
| `--version <v>` | 版を versionCode か versionName で指定する |
| `--out <dir>` | 保存先。既定はカレント |
| `-f`, `--force` | キャッシュを無視して取得し直す |
| `--no-verify` | 取得後のダイジェスト照合を行わない |
| `--dry-run` | 取得せず保存先だけ表示する |

取得したファイルはサイズと SHA-256 を照合してから確定します。照合に失敗したファイルは破棄します。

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

既定の保存先です。

| OS | パス |
|---|---|
| Windows | `%APPDATA%\apk-dl\` |
| macOS | `~/Library/Application Support/apk-dl/` |
| Linux | `$XDG_CONFIG_HOME/apk-dl/`。未設定なら `~/.config/apk-dl/` |

索引は 75 MB 前後あるため、一度取得したものを保存して再利用します。更新は `-f` か `cache --clear` で行います。

## MCP

`apk-dl mcp` は stdio で JSON-RPC を話します。実装しているメソッドは `initialize`、`tools/list`、`tools/call`、`ping` です。

ツールは `search`、`info`、`versions`、`download`、`sources`、`doctor` の 6 つです。`download` は `package` を受け取り、`out` と `dry_run` を任意で取ります。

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
