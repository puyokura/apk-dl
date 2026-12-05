mod download;
mod fdroid;
mod fsutil;
mod http;
mod mcp;
mod model;
mod state;

use model::App;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
apk-dl - APK の CLI/MCP クライアント

使い方:
  apk-dl <command> [options]

コマンド:
  search    <query>      アプリを検索する
  info      <package>    アプリの詳細を表示する
  versions  <package>    版の一覧を表示する
  get       <package>    APK を保存する
  download  <url>        URL から保存する
  sources                取得元を一覧する
  cache                  キャッシュを表示・削除する
  doctor                 疎通と保存先を確認する
  mcp                    MCP サーバーを起動する
  version                バージョンを表示する
  help                   このヘルプ

取得元は F-Droid 公式リポジトリのみです。
F-Droid に登録の無いパッケージは取得できません。
APK の URL を別途入手した場合は `apk-dl download <url>` で保存できます。

共通オプション:
  --json            結果を JSON で表示する
  --limit <n>       検索の上限。既定 20
  --version <v>     版を versionCode か versionName で指定する
  --out <dir>       保存先。既定はカレント
  -f, --force       キャッシュを無視する
  --no-verify       取得後の照合を行わない
  --dry-run         取得せず保存先だけ表示する

各コマンドのヘルプは `apk-dl help <command>` で表示します。
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(code) => ExitCode::from(code as u8),
        Err((code, message)) => {
            eprintln!("apk-dl: {message}");
            ExitCode::from(code as u8)
        }
    }
}

type CliResult = Result<i32, (i32, String)>;

const COMMAND_HELP: &[(&str, &str)] = &[
    (
        "search",
        "使い方: apk-dl search <query> [--json] [--limit <n>] [--force]\n\
         \n\
         F-Droid の索引から名前・パッケージ名・概要を部分一致で検索します。\n",
    ),
    (
        "info",
        "使い方: apk-dl info <package> [--json] [--version <v>] [--force]\n\
         \n\
         パッケージの詳細を表示します。--version は versionCode か versionName です。\n",
    ),
    (
        "versions",
        "使い方: apk-dl versions <package> [--json] [--limit <n>] [--force]\n\
         \n\
         版の一覧を表示します。既定は versionCode の降順です。\n",
    ),
    (
        "get",
        "使い方: apk-dl get <package> [--out <dir>] [--version <v>] [--dry-run]\n\
         \n\
         APK を取得して保存します。サイズと SHA-256 を照合し、\n\
         一致しないファイルは破棄します。\n",
    ),
    (
        "download",
        "使い方: apk-dl download <url> [--out <dir>] [--dry-run]\n\
         \n\
         URL をそのまま取得します。照合は行いません。\n",
    ),
    (
        "sources",
        "使い方: apk-dl sources [--json]\n\n利用できる取得元を表示します。\n",
    ),
    (
        "cache",
        "使い方: apk-dl cache [--clear] [--json]\n\nキャッシュの場所を表示します。--clear で削除します。\n",
    ),
    (
        "doctor",
        "使い方: apk-dl doctor [--json]\n\n保存先と取得元への疎通を確認します。\n",
    ),
    (
        "mcp",
        "使い方: apk-dl mcp\n\nstdio で MCP サーバーを起動します。\n",
    ),
    (
        "version",
        "使い方: apk-dl version\n\nバージョンを表示します。\n",
    ),
    (
        "help",
        "使い方: apk-dl help [command]\n\nコマンドの一覧か、指定したコマンドのヘルプを表示します。\n",
    ),
];

fn command_help(command: &str) -> Option<&'static str> {
    COMMAND_HELP
        .iter()
        .find(|(name, _)| *name == command)
        .map(|(_, text)| *text)
}

fn run(args: &[String]) -> CliResult {
    let command = match args.first() {
        Some(value) => value.as_str(),
        None => {
            println!("{USAGE}");
            return Ok(0);
        }
    };

    // `apk-dl <command> --help` と `apk-dl help <command>` を、
    // オプション解析より先に処理する。
    let rest = &args[1..];
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        let text = command_help(command).map_or(USAGE, |help| help);
        print!("{text}");
        return Ok(0);
    }
    if command == "help" {
        match rest.first().map(|value| value.as_str()) {
            Some(target) => {
                let text = command_help(target)
                    .ok_or_else(|| (2, format!("不明なコマンドです: {target}")))?;
                print!("{text}");
            }
            None => println!("{USAGE}"),
        }
        return Ok(0);
    }

    let opts = Opts::parse(rest)?;
    match command {
        "version" | "-V" | "--version" => {
            println!("apk-dl {}", env!("CARGO_PKG_VERSION"));
            Ok(0)
        }
        "sources" => cmd_sources(&opts),
        "search" => cmd_search(&opts),
        "info" => cmd_info(&opts),
        "versions" => cmd_versions(&opts),
        "get" => cmd_get(&opts),
        "download" => cmd_download(&opts),
        "cache" => cmd_cache(&opts),
        "doctor" => cmd_doctor(&opts),
        "mcp" => mcp::serve(),
        other => Err((2, format!("不明なコマンドです: {other}"))),
    }
}

#[derive(Debug)]
struct Opts {
    positional: Vec<String>,
    json: bool,
    limit: usize,
    version: String,
    out: PathBuf,
    force: bool,
    verify: bool,
    dry_run: bool,
    clear: bool,
}

impl Opts {
    fn parse(args: &[String]) -> Result<Self, (i32, String)> {
        let mut opts = Opts {
            positional: Vec::new(),
            json: false,
            limit: 20,
            version: "latest".to_string(),
            out: PathBuf::from("."),
            force: false,
            verify: true,
            dry_run: false,
            clear: false,
        };
        let mut index = 0;
        while let Some(arg) = args.get(index) {
            match arg.as_str() {
                "--json" => opts.json = true,
                "--limit" => {
                    index += 1;
                    let raw = args
                        .get(index)
                        .cloned()
                        .ok_or((2, "--limit に値がありません".to_string()))?;
                    opts.limit = raw
                        .parse()
                        .map_err(|_| (2, format!("--limit は数値で指定します: {raw}")))?;
                }
                "--version" => {
                    index += 1;
                    opts.version = args
                        .get(index)
                        .cloned()
                        .ok_or((2, "--version に値がありません".to_string()))?;
                }
                "--out" | "-o" => {
                    index += 1;
                    let value = args
                        .get(index)
                        .cloned()
                        .ok_or((2, "--out に値がありません".to_string()))?;
                    opts.out = PathBuf::from(value);
                }
                "-f" | "--force" => opts.force = true,
                "--no-verify" => opts.verify = false,
                "--dry-run" => opts.dry_run = true,
                "--clear" => opts.clear = true,
                other if other.starts_with('-') && other != "-" => {
                    return Err((2, format!("不明なオプションです: {other}")));
                }
                other => opts.positional.push(other.to_string()),
            }
            index += 1;
        }
        Ok(opts)
    }

    fn first(&self) -> Result<&str, (i32, String)> {
        self.positional
            .first()
            .map(|value| value.as_str())
            .ok_or((2, "引数が足りません".to_string()))
    }
}

fn cmd_sources(opts: &Opts) -> CliResult {
    if opts.json {
        println!(r#"[{{"source":"fdroid","kind":"index-v2"}}]"#);
        return Ok(0);
    }
    println!("fdroid  index-v2  F-Droid 公式リポジトリ");
    Ok(0)
}

fn cmd_search(opts: &Opts) -> CliResult {
    let query = opts.first()?;
    if query.trim().is_empty() {
        return Err((2, "検索語が空です".to_string()));
    }
    let metas = fdroid::search(query, opts.limit, opts.force).map_err(|e| (4, e))?;
    let apps: Vec<App> = metas.iter().map(App::from_meta).collect();
    emit(&apps, opts)
}

fn cmd_info(opts: &Opts) -> CliResult {
    let package = opts.first()?;
    let found = fdroid::lookup(package, opts.force).map_err(|e| (4, e))?;
    let found = found.ok_or_else(|| (1, format!("{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます")))?;
    let selected = found
        .version(&opts.version)
        .ok_or_else(|| (1, format!("{package} に版 {} はありません", opts.version)))?;
    let app = found.to_app(package, selected);
    emit(&[app], opts)
}

fn cmd_versions(opts: &Opts) -> CliResult {
    let package = opts.first()?;
    let found = fdroid::lookup(package, opts.force).map_err(|e| (4, e))?;
    let found = found.ok_or_else(|| (1, format!("{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます")))?;
    let mut rows = Vec::new();
    for version in &found.versions {
        rows.push((
            version.version_name.clone(),
            version.version_code,
            version.size,
            http::unix_ms_to_date(version.added_ms),
        ));
    }
    if opts.limit > 0 && rows.len() > opts.limit {
        rows.truncate(opts.limit);
    }
    if opts.json {
        let items: Vec<serde_json::Value> = rows
            .iter()
            .map(|(name, code, size, added)| {
                serde_json::json!({
                    "version_name": name,
                    "version_code": code,
                    "size": size,
                    "added": added,
                })
            })
            .collect();
        let text = serde_json::to_string_pretty(&items)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
        return Ok(0);
    }
    println!("{:<18} {:>12} {:>12}  added", "version", "code", "size");
    for (name, code, size, added) in rows {
        println!(
            "{:<18} {:>12} {:>12}  {}",
            truncate(&name, 18),
            code,
            http::human_size(size),
            added
        );
    }
    Ok(0)
}

fn cmd_get(opts: &Opts) -> CliResult {
    let package = opts.first()?;
    let found = fdroid::lookup(package, opts.force).map_err(|e| (4, e))?;
    let found = found.ok_or_else(|| (1, format!("{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます")))?;
    let selected = found
        .version(&opts.version)
        .ok_or_else(|| (1, format!("{package} に版 {} はありません", opts.version)))?;
    let asset = fdroid::asset(&found, selected);
    let options = download::Options {
        out_dir: opts.out.clone(),
        dry_run: opts.dry_run,
        verify: opts.verify,
    };
    let path = download::download(&asset, &options).map_err(|e| (3, e))?;
    if opts.json {
        let value = serde_json::json!({
            "package": package,
            "file": path.display().to_string(),
            "size": asset.size,
            "sha256": asset.sha256,
            "url": asset.url,
            "dry_run": opts.dry_run,
        });
        let text = serde_json::to_string_pretty(&value)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
    } else if opts.dry_run {
        println!("取得予定: {}", path.display());
        println!("URL: {}", asset.url);
    } else {
        println!("{}", path.display());
    }
    Ok(0)
}

fn cmd_download(opts: &Opts) -> CliResult {
    let url = opts.first()?;
    let asset = download::url_asset(url);
    let options = download::Options {
        out_dir: opts.out.clone(),
        dry_run: opts.dry_run,
        verify: false,
    };
    let path = download::download(&asset, &options).map_err(|e| (3, e))?;
    println!("{}", path.display());
    Ok(0)
}

fn cmd_cache(opts: &Opts) -> CliResult {
    if opts.clear {
        let removed =
            state::clear_cache().map_err(|e| (5, format!("キャッシュを削除できません: {e}")))?;
        if opts.json {
            println!("{{\"removed\": {removed}}}");
        } else {
            println!("キャッシュを削除しました: {removed} 件");
        }
        return Ok(0);
    }
    let dir = state::cache_dir();
    if opts.json {
        let value = serde_json::Value::String(dir.display().to_string());
        println!("{{\"dir\": {value}}}");
    } else {
        println!("{}", dir.display());
    }
    Ok(0)
}

fn cmd_doctor(opts: &Opts) -> CliResult {
    let mut checks: Vec<(String, bool, String)> = Vec::new();
    let state_dir = state::state_dir();
    checks.push((
        "state".to_string(),
        state::ensure_dir(&state_dir).is_ok(),
        state_dir.display().to_string(),
    ));
    checks.push((
        "cache".to_string(),
        state::ensure_dir(&state::cache_dir()).is_ok(),
        state::cache_dir().display().to_string(),
    ));

    match http::get(fdroid::REPO_INDEX) {
        Ok(response) => checks.push((
            "fdroid".to_string(),
            response.status == 200,
            format!(
                "HTTP {} / {} / {} bytes",
                response.status,
                response.content_type,
                response.body.len()
            ),
        )),
        Err(error) => checks.push(("fdroid".to_string(), false, error.message())),
    }

    if opts.json {
        let values: Vec<serde_json::Value> = checks
            .iter()
            .map(
                |(name, ok, detail)| serde_json::json!({"check": name, "ok": ok, "detail": detail}),
            )
            .collect();
        let text = serde_json::to_string_pretty(&values)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
    } else {
        for (name, ok, detail) in &checks {
            println!("{name:<8} {:<4} {detail}", if *ok { "ok" } else { "NG" });
        }
    }
    if checks.iter().any(|(_, ok, _)| !ok) {
        return Ok(1);
    }
    Ok(0)
}

fn emit(apps: &[App], opts: &Opts) -> CliResult {
    if opts.json {
        let text = serde_json::to_string_pretty(apps)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
        return Ok(0);
    }
    if apps.is_empty() {
        println!("該当なし");
        return Ok(0);
    }
    println!("{:<46} {:<20} {:>10}", "package", "version", "size");
    for app in apps {
        println!(
            "{:<46} {:<20} {:>10}",
            truncate(&app.package, 46),
            truncate(&app.version_name, 20),
            http::human_size(app.size)
        );
    }
    Ok(0)
}

fn truncate(text: &str, width: usize) -> String {
    let mut out: String = text.chars().take(width).collect();
    if text.chars().count() > width {
        out.push('…');
    }
    out
}
