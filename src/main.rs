mod aptoide;
mod download;
mod fdroid;
mod light;
mod fsutil;
mod http;
mod mcp;
mod model;
mod state;

use model::App;
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
apk-dl - APK を配布元から取得する CLI / MCP サーバー

使い方:
  apk-dl <command> [options]

コマンド:
  search    <query>            アプリを検索する
  info      <package>          パッケージの詳細
  versions  <package>          版の一覧
  get       <package>          APK を保存する
  download  <url>              URL を直接取得する
  sources                      利用できる取得元を一覧
  cache                        キャッシュを操作する (--clear / --dir)
  doctor                       疎通と設定を確認
  mcp                          stdio で MCP サーバーを起動
  version                      バージョンを表示
  help                         このヘルプ

共通オプション:
  --source <name>     取得元: fdroid (既定) / izzy / aptoide / all
  --json              結果を JSON で出力
  --limit <n>         検索件数の上限 (既定 20)
  --version <v>       get/info で版を指定 (versionCode か versionName)
  --out <dir>         保存先 (既定 .)
  -f, --force         キャッシュを無視して取得し直す
  --no-verify         取得後のダイジェスト照合を行わない
  --dry-run           取得せず保存先だけ表示する
  -q, --quiet         進捗表示を止める
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(code) => code,
        Err((code, msg)) => {
            eprintln!("apk-dl: {msg}");
            code
        }
    };
    ExitCode::from(code as u8)
}

type CliResult = Result<i32, (i32, String)>;

fn run(args: &[String]) -> CliResult {
    let cmd = match args.first() {
        Some(c) => c.as_str(),
        None => {
            println!("{USAGE}");
            return Ok(0);
        }
    };

    let opts = Opts::parse(&args[1..])?;
    match cmd {
        "help" | "-h" | "--help" => {
            println!("{USAGE}");
            Ok(0)
        }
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
        other => Err((2, format!("未知のコマンド: {other}（apk-dl help を参照）"))),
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
    no_verify: bool,
    dry_run: bool,
    quiet: bool,
    clear: bool,
    dir: bool,
}

impl Opts {
    fn parse(args: &[String]) -> Result<Self, (i32, String)> {
        let mut o = Opts {
            positional: Vec::new(),
            source: "fdroid".into(),
            json: false,
            limit: 20,
            version: "latest".into(),
            out: PathBuf::from("."),
            force: false,
            no_verify: false,
            dry_run: false,
            quiet: false,
            clear: false,
            dir: false,
        };
        let mut i = 0;
        while i < args.len() {
            let a = args[i].as_str();
            match a {
                "--source" => o.source = take(args, &mut i, "--source")?,
                "--json" => o.json = true,
                "--limit" => {
                    let v = take(args, &mut i, "--limit")?;
                    o.limit = v
                        .parse()
                        .map_err(|_| (2, format!("--limit は数値で指定してください: {v}")))?;
                }
                "--version" => o.version = take(args, &mut i, "--version")?,
                "--out" | "-o" => o.out = PathBuf::from(take(args, &mut i, "--out")?),
                "-f" | "--force" => o.force = true,
                "--no-verify" => o.no_verify = true,
                "--dry-run" => o.dry_run = true,
                "-q" | "--quiet" => o.quiet = true,
                "--clear" => o.clear = true,
                "--dir" => o.dir = true,
                other if other.starts_with('-') && other != "-" => {
                    return Err((2, format!("未知のオプション: {other}")));
                }
                _ => o.positional.push(a.to_string()),
            }
            i += 1;
        }
        Ok(o)
    }

    fn first(&self) -> Result<&str, (i32, String)> {
        self.positional
            .first()
            .map(|s| s.as_str())
            .ok_or((2, "引数が足りません".into()))
    }
}

fn take(args: &[String], i: &mut usize, name: &str) -> Result<String, (i32, String)> {
    *i += 1;
    args.get(*i)
        .cloned()
        .ok_or((2, format!("{name} に値がありません")))
}

//
// コマンド実装
//

fn cmd_sources(o: &Opts) -> CliResult {
    let rows: Vec<serde_json::Value> = vec![
        serde_json::json!({"source":"fdroid","kind":"index-v2","available":true,"note":"公式リポジトリ"}),
        serde_json::json!({"source":"izzy","kind":"index-v2","available":true,"note":"IzzyOnDroid"}),
        serde_json::json!({"source":"aptoide","kind":"json-api","available":true,"note":"複数ストア横断"}),
        serde_json::json!({"source":"apkpure","kind":"protobuf","available":false,"note":"403 により停止中"}),
        serde_json::json!({"source":"play","kind":"google-play","available":false,"note":"認証トークンが必要なため未対応"}),
    ];
    if o.json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    } else {
        for r in &rows {
            println!(
                "{:<8} {:<10} {:<6} {}",
                r["source"].as_str().unwrap(),
                r["kind"].as_str().unwrap(),
                if r["available"].as_bool().unwrap() { "ok" } else { "no" },
                r["note"].as_str().unwrap()
            );
        }
    }
    Ok(0)
}

fn cmd_search(o: &Opts) -> CliResult {
    let query = o.first()?;
    if query.trim().is_empty() {
        return Err((2, "検索語が空です".into()));
    }
    let mut all: Vec<App> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for source in sources_of(&o.source)? {
        let r = match source {
            "fdroid" | "izzy" => fdroid::search(source, query, o.limit, o.force)
                .map(|entries| entries.iter().map(entry_to_app).collect::<Vec<_>>())
                .map_err(|e| e.message()),
            "aptoide" => aptoide::search(query, o.limit, false).map_err(|e| e.message()),
            _ => Err(format!("未対応の取得元: {source}")),
        };
        match r {
            Ok(mut items) => all.append(&mut items),
            Err(e) => errors.push(format!("{source}: {e}")),
        }
    }

    if all.is_empty() && !errors.is_empty() {
        return Err((4, errors.join(" / ")));
    }
    if o.limit > 0 && all.len() > o.limit {
        all.truncate(o.limit);
    }
    emit(&all, o);
    Ok(0)
}

fn cmd_info(o: &Opts) -> CliResult {
    let pkg = o.first()?;
    let mut items: Vec<App> = Vec::new();
    let mut version_missing: Option<String> = None;
    for source in sources_of(&o.source)? {
        let r = match source {
            "fdroid" | "izzy" => fdroid::lookup(source, pkg, o.force)
                .map_err(|e| e.message())
                .and_then(|found| match found {
                    None => Ok(Vec::new()),
                    Some(pp) => match pp.to_app_for(&o.version) {
                        Some(app) => Ok(vec![app]),
                        None => Err(format!("{pkg} に版 {} がありません", o.version)),
                    },
                }),
            "aptoide" => aptoide::version_of(pkg, &o.version).map_err(|e| e.message()),
            _ => Err(format!("未対応の取得元: {source}")),
        };
        match r {
            Ok(mut v) => items.append(&mut v),
            Err(e) => {
                if e.contains("に版 ") {
                    version_missing = Some(e);
                } else if o.source != "all" {
                    return Err((4, format!("{source}: {e}")));
                }
            }
        }
    }
    if let Some(m) = version_missing {
        return Err((1, m));
    }
    if items.is_empty() {
        return Err((1, format!("{pkg} が見つかりません")));
    }
    emit(&items, o);
    Ok(0)
}

fn cmd_versions(o: &Opts) -> CliResult {
    let pkg = o.first()?;
    let mut rows: Vec<serde_json::Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for source in sources_of(&o.source)? {
        match source {
            "fdroid" | "izzy" => match fdroid::lookup(source, pkg, o.force) {
                Ok(Some(p)) => {
                    for v in &p.versions {
                        rows.push(serde_json::json!({
                            "source": source,
                            "version_name": v.version_name,
                            "version_code": v.version_code,
                            "size": v.size,
                            "added": http::unix_ms_to_date(v.added_ms),
                            "min_sdk": v.min_sdk,
                            "target_sdk": v.target_sdk,
                            "sha256": v.sha256,
                        }));
                    }
                }
                Ok(None) => errors.push(format!("{source}: {pkg} が索引にありません")),
                Err(e) => errors.push(format!("{source}: {}", e.message())),
            },
            "aptoide" => match aptoide::versions(pkg, o.limit.max(1) * 5) {
                Ok(apps) => {
                    for a in apps {
                        rows.push(serde_json::json!({
                            "source": "aptoide",
                            "version_name": a.version_name,
                            "version_code": a.version_code,
                            "size": a.size,
                            "added": a.updated,
                            "store": a.store,
                            "md5": a.md5,
                        }));
                    }
                }
                Err(e) => errors.push(format!("aptoide: {}", e.message())),
            },
            _ => {}
        }
    }

    if rows.is_empty() {
        return Err((1, errors.join(" / ")));
    }
    if o.limit > 0 && rows.len() > o.limit {
        rows.truncate(o.limit);
    }

    if o.json {
        println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    } else {
        println!(
            "{:<8} {:<16} {:>10} {:>12}  {}",
            "source", "version", "code", "size", "added"
        );
        for r in &rows {
            println!(
                "{:<8} {:<16} {:>10} {:>12}  {}",
                r["source"].as_str().unwrap_or(""),
                truncate(r["version_name"].as_str().unwrap_or(""), 16),
                r["version_code"].as_i64().unwrap_or(0),
                http::human_size(r["size"].as_u64().unwrap_or(0)),
                r["added"].as_str().unwrap_or("")
            );
        }
    }
    Ok(0)
}

fn cmd_get(o: &Opts) -> CliResult {
    let pkg = o.first()?;
    let asset = resolve_asset(pkg, &o.source, &o.version, o.force)?;
    let dl = download::Options {
        out_dir: o.out.clone(),
        dry_run: o.dry_run,
        progress: if o.quiet { download::Progress::Off } else { download::Progress::On },
        no_verify: o.no_verify,
    };
    let path = download::download(&asset, &dl).map_err(|e| (3, e))?;

    if o.json {
        let v = serde_json::json!({
            "package": pkg,
            "file": path.display().to_string(),
            "size": asset.size,
            "sha256": asset.sha256,
            "md5": asset.md5,
            "url": asset.url,
            "dry_run": o.dry_run,
        });
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
    } else if o.dry_run {
        println!("取得予定: {}", path.display());
        println!("URL: {}", asset.url);
    } else {
        println!("{}", path.display());
    }
    Ok(0)
}

fn cmd_download(o: &Opts) -> CliResult {
    let url = o.first()?;
    let name = url.split('?').next().unwrap_or(url).rsplit('/').next().unwrap_or("download.apk");
    let asset = model::Asset {
        url: url.to_string(),
        file_name: fsutil::safe_filename(name),
        size: 0,
        sha256: String::new(),
        md5: String::new(),
    };
    let dl = download::Options {
        out_dir: o.out.clone(),
        dry_run: o.dry_run,
        progress: if o.quiet { download::Progress::Off } else { download::Progress::On },
        no_verify: true,
    };
    let path = download::download(&asset, &dl).map_err(|e| (3, e))?;
    println!("{}", path.display());
    Ok(0)
}

fn cmd_cache(o: &Opts) -> CliResult {
    if o.clear {
        let n = state::clear_cache().map_err(|e| (5, format!("キャッシュを消せません: {e}")))?;
        if o.json {
            println!("{}", serde_json::json!({"removed": n}));
        } else {
            println!("キャッシュを削除しました: {n} 件");
        }
        return Ok(0);
    }
    let dir = state::cache_dir();
    if o.json {
        println!("{}", serde_json::json!({"dir": dir.display().to_string()}));
    } else {
        println!("{}", dir.display());
    }
    Ok(0)
}

fn cmd_doctor(o: &Opts) -> CliResult {
    let mut checks: Vec<(String, bool, String)> = Vec::new();
    let dir = state::state_dir();
    checks.push((
        "state-dir".into(),
        true,
        dir.display().to_string(),
    ));
    checks.push((
        "cache-dir".into(),
        state::ensure_dir(&state::cache_dir()).is_ok(),
        state::cache_dir().display().to_string(),
    ));

    for (name, url) in [
        ("fdroid", fdroid::FDROID.index_url),
        ("izzy", fdroid::IZZY.index_url),
    ] {
        let r = http::get_with(url, &[("Accept", "application/json")]);
        let line = match &r {
            Ok((status, body)) => format!("HTTP {status} / {} bytes", body.len()),
            Err(e) => e.message(),
        };
        checks.push((name.into(), r.is_ok(), line));
    }

    let r = http::get_with(
        "https://ws75.aptoide.com/api/7/apps/search/query=termux/limit=1",
        &[("Accept", "application/json")],
    );
    let line = match &r {
        Ok((status, body)) => format!("HTTP {status} / {} bytes", body.len()),
        Err(e) => e.message(),
    };
    checks.push(("aptoide".into(), r.is_ok(), line));

    if o.json {
        let rows: Vec<serde_json::Value> = checks
            .iter()
            .map(|(n, ok, d)| serde_json::json!({"check": n, "ok": ok, "detail": d}))
            .collect();
        println!("{}", serde_json::to_string_pretty(&rows).unwrap());
    } else {
        for (n, ok, d) in &checks {
            println!("{:<12} {:<4} {}", n, if *ok { "ok" } else { "NG" }, d);
        }
    }
    if checks.iter().any(|(_, ok, _)| !*ok) {
        return Ok(1);
    }
    Ok(0)
}

//
// 共通
//

fn entry_to_app(e: &light::Entry) -> App {
    App {
        source: e.source.clone(),
        package: e.package.clone(),
        name: e.name.clone(),
        version_name: e.version_name.clone(),
        version_code: e.version_code,
        store: String::new(),
        size: e.size,
        updated: http::unix_ms_to_date(e.updated_ms),
        developer: String::new(),
        summary: e.summary.clone(),
        license: e.license.clone(),
        source_code: e.source_code.clone(),
        icon: String::new(),
        sha256: String::new(),
        md5: String::new(),
        signature: String::new(),
        permissions: Vec::new(),
        download_url: String::new(),
        url: String::new(),
        description: String::new(),
        issue_tracker: String::new(),
        web_site: String::new(),
        categories: Vec::new(),
        nativecode: Vec::new(),
        last_updated_ms: e.updated_ms,
    }
}

fn sources_of(source: &str) -> Result<Vec<&'static str>, (i32, String)> {
    Ok(match source {
        "all" => vec!["fdroid", "izzy", "aptoide"],
        "fdroid" => vec!["fdroid"],
        "izzy" => vec!["izzy"],
        "aptoide" => vec!["aptoide"],
        "apkpure" => {
            return Err((
                3,
                "apkpure は 403 により停止中です。--source fdroid / izzy / aptoide を使ってください"
                    .into(),
            ))
        }
        "play" => {
            return Err((
                1,
                "play は未対応です。Google Play の取得には認証トークンが必要です".into(),
            ))
        }
        other => return Err((2, format!("未知の取得元: {other}")))
    })
}

fn resolve_asset(pkg: &str, source: &str, version: &str, force: bool) -> Result<model::Asset, (i32, String)> {
    let mut notes: Vec<String> = Vec::new();
    for src in sources_of(source)? {
        let r: Result<Option<model::Asset>, String> = match src {
            "fdroid" | "izzy" => fdroid::lookup(src, pkg, force)
                .map_err(|e| e.message())
                .map(|p| p.and_then(|pp| pp.version(version).map(|v| fdroid::asset_for(&pp, v)))),
            "aptoide" => aptoide::version_of(pkg, version)
                .map_err(|e| e.message())
                .map(|apps| apps.first().and_then(aptoide::asset_for)),
            _ => Err(format!("未対応の取得元: {src}")),
        };
        match r {
            Ok(Some(a)) => return Ok(a),
            Ok(None) => notes.push(format!("{src}: 版 {version} がありません")),
            Err(e) => notes.push(format!("{src}: {e}")),
        }
    }
    Err((
        1,
        format!("{pkg} の配布物を取得できません（{}）", notes.join(" / ")),
    ))
}

fn emit(items: &[App], o: &Opts) {
    if o.json {
        println!("{}", serde_json::to_string_pretty(items).unwrap());
        return;
    }
    if items.is_empty() {
        println!("該当なし");
        return;
    }
    println!(
        "{:<8} {:<34} {:<16} {:>10}  {}",
        "source", "package", "version", "size", "store"
    );
    for a in items {
        println!(
            "{:<8} {:<34} {:<16} {:>10}  {}",
            a.source,
            truncate(&a.package, 34),
            truncate(&a.version_name, 16),
            http::human_size(a.size),
            a.store
        );
    }
}

fn truncate(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}
