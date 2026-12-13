mod apkpure;
mod aptoide;
mod codec;
mod download;
mod fdroid;
mod fsutil;
mod http;
mod mcp;
mod model;
mod state;
mod wire;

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
  sources                取得元を一覧する
  mcp                    MCP サーバーを起動する
  version                バージョンを表示する
  help                   このヘルプ

取得元:
  apkpure               APKPure API（既定）
  fdroid                F-Droid 公式リポジトリ（公式とミラー）
  aptoide               Aptoide 公開 API
  izzy                  IzzyOnDroid リポジトリ
  archive               F-Droid Archive
  guardian              Guardian Project リポジトリ
  all                   主要 3 系統を検索。取得は APKPure を優先

共通オプション:
  --source <name>   取得元。apkpure (既定) / fdroid / aptoide / all / izzy / archive / guardian
  --json            結果を JSON で表示する
  --limit <n>       検索の上限。既定 20
  --version <v>     版を versionCode か versionName で指定する
  --out <dir>       保存先。既定はカレント
  -f, --force       版一覧を取得し直す
  --no-verify       取得後の照合を行わない

各コマンドのヘルプは `apk-dl help <command>` で表示します。
";

const COMMAND_HELP: &[(&str, &str)] = &[
    (
        "search",
        "使い方: apk-dl search <query> [--source apkpure|fdroid|aptoide|all|izzy] [--json] [--limit <n>]\n\
         \n\
         APKPure は名前・パッケージ名で検索します。F-Droid は索引の部分一致です。\n",
    ),
    (
        "info",
        "使い方: apk-dl info <package> [--source apkpure|fdroid|aptoide|all|izzy] [--json] [--version <v>]\n\
         \n\
         パッケージの詳細を表示します。--version は versionCode か versionName です。\n",
    ),
    (
        "versions",
        "使い方: apk-dl versions <package> [--source apkpure|fdroid|aptoide|all|izzy] [--json] [--limit <n>] [--force]\n\
         \n\
         版の一覧を表示します。既定は versionCode の降順です。\n",
    ),
    (
        "get",
        "使い方: apk-dl get <package> [--source apkpure|fdroid|aptoide|all|izzy] [--out <dir>] [--version <v>]\n\
         \n\
         APK を取得して保存します。SHA-1 が分かる場合は照合し、\n\
         一致しないファイルは破棄します。\n",
    ),
    (
        "sources",
        "使い方: apk-dl sources [--json]\n\n利用できる取得元を表示します。\n",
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

fn run(args: &[String]) -> CliResult {
    let command = match args.first() {
        Some(value) => value.as_str(),
        None => {
            println!("{USAGE}");
            return Ok(0);
        }
    };
    let rest = &args[1..];
    if rest.iter().any(|arg| arg == "--help" || arg == "-h") {
        print!("{}", command_help(command).unwrap_or(USAGE));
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
        "mcp" => mcp::serve(),
        other => Err((2, format!("不明なコマンドです: {other}"))),
    }
}

#[derive(Debug)]
struct Opts {
    positional: Vec<String>,
    source: String,
    json: bool,
    limit: usize,
    version: String,
    out: PathBuf,
    force: bool,
    verify: bool,
    dry_run: bool,
}

impl Opts {
    fn parse(args: &[String]) -> Result<Self, (i32, String)> {
        let mut opts = Opts {
            positional: Vec::new(),
            source: "apkpure".to_string(),
            json: false,
            limit: 20,
            version: "latest".to_string(),
            out: PathBuf::from("."),
            force: false,
            verify: true,
            dry_run: false,
        };
        let mut index = 0;
        while let Some(arg) = args.get(index) {
            match arg.as_str() {
                "--source" => {
                    index += 1;
                    opts.source = args
                        .get(index)
                        .cloned()
                        .ok_or((2, "--source に値がありません".to_string()))?;
                }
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
                other if other.starts_with('-') && other != "-" => {
                    return Err((2, format!("不明なオプションです: {other}")));
                }
                other => opts.positional.push(other.to_string()),
            }
            index += 1;
        }
        if !matches!(
            opts.source.as_str(),
            "apkpure" | "fdroid" | "aptoide" | "all" | "izzy" | "archive" | "guardian"
        ) {
            return Err((2, format!("不明な取得元です: {}", opts.source)));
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
    let rows = [
        ("apkpure", "protobuf", "APKPure API"),
        ("fdroid", "index-v2", "F-Droid 公式リポジトリ"),
        ("aptoide", "json", "Aptoide 公開 API"),
        ("izzy", "index-v2", "IzzyOnDroid"),
        ("archive", "index-v2", "F-Droid Archive"),
        ("guardian", "index-v2", "Guardian Project"),
        ("all", "both", "主要 3 系統を検索。取得は APKPure を優先"),
    ];
    if opts.json {
        let values: Vec<serde_json::Value> = rows
            .iter()
            .map(|(name, kind, note)| {
                serde_json::json!({"source": name, "kind": kind, "note": note})
            })
            .collect();
        let text = serde_json::to_string_pretty(&values)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
        return Ok(0);
    }
    for (name, kind, note) in rows {
        println!("{name:<8} {kind:<10} {note}");
    }
    Ok(0)
}

fn cmd_search(opts: &Opts) -> CliResult {
    let query = opts.first()?;
    if query.trim().is_empty() {
        return Err((2, "検索語が空です".to_string()));
    }
    let mut apps: Vec<App> = Vec::new();
    let all = opts.source == "all";
    if all || opts.source == "apkpure" {
        apps.extend(apkpure::search(query, opts.limit, 1).map_err(|e| (4, e))?);
    }
    let fddroid_family = matches!(
        opts.source.as_str(),
        "fdroid" | "izzy" | "archive" | "guardian"
    );
    if (all || fddroid_family) && remaining(opts.limit, apps.len()) > 0 {
        let repo = fdroid_repo(&opts.source);
        let metas = fdroid::search(&repo, query, remaining(opts.limit, apps.len()), opts.force)
            .map_err(|e| (4, e))?;
        let known: Vec<String> = apps.iter().map(|app| app.package.clone()).collect();
        for meta in metas {
            if known.contains(&meta.package) {
                continue;
            }
            apps.push(App::from_meta(repo.name, &meta));
        }
    }
    if (all || opts.source == "aptoide") && remaining(opts.limit, apps.len()) > 0 {
        let rows = aptoide::search(query, remaining(opts.limit, apps.len())).map_err(|e| (4, e))?;
        let known: Vec<String> = apps.iter().map(|app| app.package.clone()).collect();
        for app in rows {
            if known.contains(&app.package) {
                continue;
            }
            apps.push(app);
        }
    }
    if opts.limit > 0 && apps.len() > opts.limit {
        apps.truncate(opts.limit);
    }
    emit(&apps, opts)
}

fn fdroid_repo(source: &str) -> fdroid::Repo {
    match source {
        "izzy" => fdroid::IZZY,
        "archive" => fdroid::ARCHIVE,
        "guardian" => fdroid::GUARDIAN,
        _ => fdroid::F_DROID,
    }
}

fn remaining(limit: usize, len: usize) -> usize {
    if limit == 0 {
        usize::MAX
    } else {
        limit.saturating_sub(len)
    }
}

fn is_latest(want: &str) -> bool {
    let trimmed = want.trim();
    trimmed.is_empty() || trimmed == "latest"
}

fn apkpure_info(package: &str, opts: &Opts) -> Result<Option<App>, (i32, String)> {
    let detail = match apkpure::detail(package).map_err(|e| (4, e))? {
        Some(detail) => detail,
        None => return Ok(None),
    };
    let chosen = select_version(&detail.versions, &detail.latest, &opts.version);
    if chosen.is_none() && !is_latest(&opts.version) {
        return Err((
            1,
            format!("{package} に版 {} はありません", opts.version.trim()),
        ));
    }
    Ok(Some(detail.to_app(chosen)))
}

fn fdroid_info(package: &str, opts: &Opts) -> Result<Option<App>, (i32, String)> {
    let found = match fdroid::lookup(&fdroid_repo(&opts.source), package, opts.force)
        .map_err(|e| (4, e))?
    {
        Some(found) => found,
        None => return Ok(None),
    };
    let chosen = found.version(&opts.version);
    if chosen.is_none() && !is_latest(&opts.version) {
        return Err((
            1,
            format!("{package} に版 {} はありません", opts.version.trim()),
        ));
    }
    let version = match chosen {
        Some(value) => value,
        None => match found.versions.first() {
            Some(value) => value,
            None => return Err((1, format!("{package} に版がありません"))),
        },
    };
    Ok(Some(found.to_app(package, version)))
}

fn aptoide_info(package: &str, opts: &Opts) -> Result<Option<App>, (i32, String)> {
    let entry = match aptoide::lookup(package).map_err(|e| (4, e))? {
        Some(entry) => entry,
        None => return Ok(None),
    };
    if !is_latest(&opts.version) {
        return Err((1, "aptoide は版指定の取得に対応していません".to_string()));
    }
    Ok(Some(entry.to_app()))
}

fn aptoide_version_rows(
    package: &str,
    opts: &Opts,
) -> Result<Vec<serde_json::Value>, (i32, String)> {
    let limit = if opts.limit == 0 { 20 } else { opts.limit };
    let rows = aptoide::versions(package, limit).map_err(|e| (4, e))?;
    Ok(rows
        .iter()
        .map(|row| {
            serde_json::json!({
                "source": "aptoide",
                "version_name": row.version_name,
                "version_code": row.version_code,
                "size": row.size,
            })
        })
        .collect())
}

fn aptoide_asset(package: &str, opts: &Opts) -> Result<Option<model::Asset>, (i32, String)> {
    let entry = match aptoide::lookup(package).map_err(|e| (4, e))? {
        Some(entry) => entry,
        None => return Ok(None),
    };
    if !is_latest(&opts.version) {
        return Err((1, "aptoide は版指定の取得に対応していません".to_string()));
    }
    Ok(Some(aptoide::asset(&entry)))
}

fn cmd_info(opts: &Opts) -> CliResult {
    let package = opts.first()?;
    let found = match opts.source.as_str() {
        "apkpure" => apkpure_info(package, opts)?
            .ok_or_else(|| (1, format!("{package} は apkpure にありません")))?,
        "fdroid" | "izzy" | "archive" | "guardian" => fdroid_info(package, opts)?
            .ok_or_else(|| (1, format!("{package} は fdroid にありません")))?,
        "aptoide" => aptoide_info(package, opts)?
            .ok_or_else(|| (1, format!("{package} は aptoide にありません")))?,
        _ => match apkpure_info(package, opts)? {
            Some(app) => app,
            None => match fdroid_info(package, opts)? {
                Some(app) => app,
                None => aptoide_info(package, opts)?
                    .ok_or_else(|| (1, format!("{package} はどの取得元にもありません")))?,
            },
        },
    };
    emit(&[found], opts)
}

fn select_version<'a>(
    versions: &'a [apkpure::Version],
    latest: &'a Option<apkpure::Version>,
    want: &str,
) -> Option<&'a apkpure::Version> {
    let trimmed = want.trim();
    if trimmed.is_empty() || trimmed == "latest" {
        return None;
    }
    if let Ok(code) = trimmed.parse::<i64>() {
        if let Some(found) = versions.iter().find(|v| v.version_code == code) {
            return Some(found);
        }
    }
    let _ = latest;
    versions.iter().find(|v| v.version_name == trimmed)
}

fn apkpure_version_rows(package: &str) -> Result<Vec<serde_json::Value>, (i32, String)> {
    let versions = apkpure::versions(package).map_err(|e| (4, e))?;
    Ok(versions
        .iter()
        .map(|version| {
            serde_json::json!({
                "source": "apkpure",
                "version_name": version.version_name,
                "version_code": version.version_code,
                "size": version.size,
                "type": version.asset_type,
                "sha1": version.sha1,
            })
        })
        .collect())
}

fn fdroid_version_rows(
    package: &str,
    opts: &Opts,
) -> Result<Vec<serde_json::Value>, (i32, String)> {
    let found = match fdroid::lookup(&fdroid_repo(&opts.source), package, opts.force)
        .map_err(|e| (4, e))?
    {
        Some(found) => found,
        None => return Ok(Vec::new()),
    };
    Ok(found
        .versions
        .iter()
        .map(|version| {
            serde_json::json!({
                "source": "fdroid",
                "version_name": version.version_name,
                "version_code": version.version_code,
                "size": version.size,
                "added": http::unix_ms_to_date(version.added_ms),
            })
        })
        .collect())
}

fn apkpure_asset(package: &str, opts: &Opts) -> Result<Option<model::Asset>, (i32, String)> {
    let detail = match apkpure::detail(package).map_err(|e| (4, e))? {
        Some(detail) => detail,
        None => return Ok(None),
    };
    let chosen = match select_version(&detail.versions, &detail.latest, &opts.version) {
        Some(version) => version.clone(),
        None if is_latest(&opts.version) => match detail.latest.clone() {
            Some(version) => version,
            None => return Err((1, format!("{package} に配布物がありません"))),
        },
        None => {
            return Err((
                1,
                format!("{package} に版 {} はありません", opts.version.trim()),
            ))
        }
    };
    Ok(Some(apkpure::asset(&chosen)))
}

fn fdroid_asset(package: &str, opts: &Opts) -> Result<Option<model::Asset>, (i32, String)> {
    let found = match fdroid::lookup(&fdroid_repo(&opts.source), package, opts.force)
        .map_err(|e| (4, e))?
    {
        Some(found) => found,
        None => return Ok(None),
    };
    let version = found.version(&opts.version).ok_or_else(|| {
        (
            1,
            format!("{package} に版 {} はありません", opts.version.trim()),
        )
    })?;
    Ok(Some(fdroid::asset(&found, version)))
}

fn cmd_versions(opts: &Opts) -> CliResult {
    let package = opts.first()?;
    let mut rows: Vec<serde_json::Value> = match opts.source.as_str() {
        "fdroid" | "izzy" | "archive" | "guardian" => fdroid_version_rows(package, opts)?,
        "apkpure" => apkpure_version_rows(package)?,
        "aptoide" => aptoide_version_rows(package, opts)?,
        _ => {
            let mut rows = apkpure_version_rows(package)?;
            if rows.is_empty() {
                rows = fdroid_version_rows(package, opts)?;
            }
            if rows.is_empty() {
                rows = aptoide_version_rows(package, opts)?;
            }
            rows
        }
    };
    if rows.is_empty() {
        return Err((1, format!("{package} の版が取得できません")));
    }
    if opts.limit > 0 && rows.len() > opts.limit {
        rows.truncate(opts.limit);
    }
    if opts.json {
        let text = serde_json::to_string_pretty(&rows)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
        return Ok(0);
    }
    println!("{:<20} {:>12} {:>12}  type", "version", "code", "size");
    for row in &rows {
        let name = row["version_name"].as_str().unwrap_or("");
        let code = row["version_code"].as_i64().unwrap_or(0);
        let size = row["size"].as_u64().unwrap_or(0);
        let kind = row["type"].as_str().unwrap_or("");
        println!(
            "{:<20} {:>12} {:>12}  {}",
            truncate(name, 20),
            code,
            http::human_size(size),
            kind
        );
    }
    Ok(0)
}

fn resolve_asset(package: &str, opts: &Opts) -> Result<model::Asset, (i32, String)> {
    match opts.source.as_str() {
        "apkpure" => apkpure_asset(package, opts)?
            .ok_or_else(|| (1, format!("{package} は apkpure にありません"))),
        "fdroid" | "izzy" | "archive" | "guardian" => fdroid_asset(package, opts)?
            .ok_or_else(|| (1, format!("{package} は fdroid にありません"))),
        "aptoide" => aptoide_asset(package, opts)?
            .ok_or_else(|| (1, format!("{package} は aptoide にありません"))),
        _ => match apkpure_asset(package, opts)? {
            Some(asset) => Ok(asset),
            None => match fdroid_asset(package, opts)? {
                Some(asset) => Ok(asset),
                None => aptoide_asset(package, opts)?
                    .ok_or_else(|| (1, format!("{package} はどの取得元にもありません"))),
            },
        },
    }
}

fn cmd_get(opts: &Opts) -> CliResult {
    let packages: Vec<String> = opts.positional.clone();
    if packages.is_empty() {
        return Err((2, "パッケージ名を指定してください".to_string()));
    }
    let options = download::Options {
        out_dir: opts.out.clone(),
        dry_run: opts.dry_run,
        verify: opts.verify,
    };
    let mut results: Vec<serde_json::Value> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for package in &packages {
        match resolve_asset(package, opts) {
            Ok(asset) => match download::download(&asset, &options) {
                Ok(path) => {
                    if !opts.json {
                        println!("{}", path.display());
                    }
                    results.push(serde_json::json!({
                        "package": package,
                        "file": path.display().to_string(),
                        "size": asset.size,
                        "sha1": asset.sha1,
                        "sha256": asset.sha256,
                        "url": asset.url,
                    }));
                }
                Err(message) => {
                    eprintln!("apk-dl: {package}: {message}");
                    failures.push(format!("{package}: {message}"));
                }
            },
            Err((_, message)) => {
                eprintln!("apk-dl: {package}: {message}");
                failures.push(format!("{package}: {message}"));
            }
        }
    }
    if opts.json {
        let text = serde_json::to_string_pretty(&results)
            .map_err(|e| (6, format!("JSON を作れません: {e}")))?;
        println!("{text}");
    }
    if !failures.is_empty() {
        return Err((3, format!("{} 件が失敗しました", failures.len())));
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
    println!(
        "{:<7} {:<44} {:<20} {:>10}",
        "source", "package", "version", "size"
    );
    for app in apps {
        println!(
            "{:<7} {:<44} {:<20} {:>10}",
            app.source,
            truncate(&app.package, 44),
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
