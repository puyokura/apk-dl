# apk-dl

APK 配布元の CLI/MCP クライアント。Rust の単一バイナリで動く。

## 取得元

| source | 方式 | 状態 |
|---|---|---|
| `fdroid` | F-Droid 公式リポジトリの `index-v2.json` | 利用可 |
| `izzy` | IzzyOnDroid リポジトリの `index-v2.json` | 利用可 |
| `aptoide` | Aptoide の JSON API。複数ストアを横断する | 利用可 |
| `apkpure` | protobuf の専用 API | 停止中。HTTP 403 を返すため送信しない |
| `play` | Google Play | 未対応。認証トークンが必要 |

`--source` の既定は `fdroid`。`all` を指定すると `fdroid`・`izzy`・`aptoide` を順に引く。

## インストール

```sh
cargo build --release
```

生成物は `target/release/apk-dl`（Windows は `apk-dl.exe`）。

## 使い方

```sh
apk-dl search connectbot
apk-dl search termux --source all --limit 10
apk-dl info org.connectbot --source fdroid
apk-dl versions org.connectbot --source fdroid
apk-dl get org.connectbot --out ./downloads
apk-dl get com.termux --source aptoide --version 118 --out ./downloads
apk-dl download https://example.com/app.apk --out ./downloads
apk-dl sources
apk-dl doctor
apk-dl mcp
```

## コマンド

| コマンド | 説明 |
|---|---|
| `search <query>` | 名前・パッケージ名・概要の部分一致で検索する |
| `info <package>` | パッケージの詳細を返す。`--version` で版を選べる |
| `versions <package>` | 版の一覧を返す |
| `get <package>` | APK を取得して保存する |
| `download <url>` | URL を直接取得する |
| `sources` | 取得元の一覧と状態を返す |
| `cache` | キャッシュの場所を表示する。`--clear` で削除する |
| `doctor` | 各取得元への疎通と保存先を確認する |
| `mcp` | stdio で MCP サーバーを起動する |
| `version` | バージョンを表示する |
| `help` | ヘルプを表示する |

## 共通オプション

| オプション | 説明 |
|---|---|
| `--source <name>` | 取得元。`fdroid`・`izzy`・`aptoide`・`all` |
| `--json` | 結果を JSON で出力する |
| `--limit <n>` | 件数の上限。既定は 20 |
| `--version <v>` | 版を versionCode か versionName で指定する。既定は最新 |
| `--out <dir>` | 保存先ディレクトリ。既定はカレント |
| `-f`, `--force` | キャッシュを無視して取得し直す |
| `--no-verify` | 取得後のダイジェスト照合を行わない |
| `--dry-run` | 取得せず保存先だけ表示する |
| `-q`, `--quiet` | 進捗表示を止める |

未知のオプションと未知の取得元は実行前にエラーで止まる。黙って無視しない。

## 検証

取得したファイルはサイズとダイジェストを照合してから確定する。F-Droid と IzzyOnDroid は SHA-256、Aptoide は MD5 を使う。一致しなければ破棄してエラーを返す。

保存は一時ファイルへ書き、照合を通ったものだけを最終名へ rename する。途中で落ちても壊れたファイルは残らない。

ダイジェスト照合を外したいときは `--no-verify` を付ける。`download` は照合に使う値を持たないため、常に照合しない。

## 終了コード

| 値 | 意味 |
|---|---|
| 0 | 成功 |
| 1 | 対象が見つからない。版が無い。未対応の取得元 |
| 2 | 引数かオプションが不正 |
| 3 | 取得の失敗。HTTP 403・429 で拒否された場合を含む |
| 4 | 応答を解釈できない |

## MCP

`apk-dl mcp` は stdio で JSON-RPC を話す。実装済みメソッドは `initialize`、`tools/list`、`tools/call`、`ping`。

ツールは `search`、`info`、`versions`、`download`、`sources`、`doctor` の 6 つ。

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

`tools/call` は別スレッドで走る。長い取得の途中でも軽いツールは応答する。

## 状態とキャッシュ

| 環境変数 | 用途 |
|---|---|
| `APK_DL_HOME` | 状態とキャッシュの保存先を上書きする |

既定の保存先:

| OS | パス |
|---|---|
| Windows | `%APPDATA%\apk-dl\` |
| macOS | `~/Library/Application Support/apk-dl/` |
| Linux | `$XDG_CONFIG_HOME/apk-dl/`（未設定なら `~/.config/apk-dl/`） |

リポジトリの索引は 24〜76 MB ある。取得したものは保存し、検索用には必要な項目だけを持つ軽量な索引を作って再利用する。索引が更新されると軽量索引も作り直す。無効化は `-f` か `cache --clear`。

## ライセンス

AGPL-3.0-only。`LICENSE` を参照。
