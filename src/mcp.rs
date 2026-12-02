use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{channel, Sender};

const PROTOCOL: &str = "2024-11-05";

/// stdio の JSON-RPC サーバー。
///
/// `tools/call` は別スレッドへ渡す。長い取得が走っても、後続の軽い要求は
/// 先に応答できる（リードループは読むだけ）。
pub fn serve() -> Result<i32, (i32, String)> {
    let (tx, rx) = channel::<String>();
    let writer = Writer::start(rx, tx);

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| (5, format!("stdin を読めません: {e}")))?;
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                writer.send(json!({"jsonrpc":"2.0","id":null,
                    "error":{"code":-32700,"message":format!("JSON を解釈できません: {e}")}}));
                continue;
            }
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

        if id.is_null() {
            // 通知には応答を返さない。
            if method == "notifications/initialized" || method == "exit" {
                continue;
            }
        }

        match method {
            "initialize" => writer.send(json!({
                "jsonrpc":"2.0","id":id,
                "result":{
                    "protocolVersion":PROTOCOL,
                    "capabilities":{"tools":{}},
                    "serverInfo":{"name":"apk-dl","version":env!("CARGO_PKG_VERSION")}
                }
            })),
            "tools/list" => writer.send(json!({"jsonrpc":"2.0","id":id,
                "result":{"tools": tools()}})),
            "tools/call" => {
                let out = writer.clone_sender();
                let req = req.clone();
                std::thread::spawn(move || {
                    let reply = call_tool(&req, id);
                    let _ = out.send(reply.to_string());
                });
            }
            "ping" => writer.send(json!({"jsonrpc":"2.0","id":id,"result":{}})),
            "notifications/initialized" | "exit" => {}
            _ => writer.send(json!({"jsonrpc":"2.0","id":id,
                "error":{"code":-32601,"message":format!("未対応のメソッド: {method}")}})),
        }
    }
    writer.shutdown();
    Ok(0)
}

/// 複数スレッドから 1 本の stdout へ書く。行の混線を防ぐため直列化する。
struct Writer {
    tx: Sender<String>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl Writer {
    fn start(rx: std::sync::mpsc::Receiver<String>, tx: Sender<String>) -> Self {
        let handle = std::thread::spawn(move || {
            let out = io::stdout();
            let mut lock = out.lock();
            for line in rx {
                if writeln!(lock, "{line}").is_err() {
                    break;
                }
                let _ = lock.flush();
            }
        });
        Writer {
            tx,
            handle: Some(handle),
        }
    }

    fn send(&self, v: Value) {
        let _ = self.tx.send(v.to_string());
    }

    fn clone_sender(&self) -> Sender<String> {
        self.tx.clone()
    }

    fn shutdown(self) {
        drop(self.tx);
        if let Some(h) = self.handle {
            let _ = h.join();
        }
    }
}

fn tools() -> Value {
    json!([
        {
            "name":"search",
            "description":"アプリを検索する。source は fdroid / izzy / aptoide / all。",
            "inputSchema":{
                "type":"object",
                "properties":{
                    "query":{"type":"string","description":"アプリ名またはパッケージ名"},
                    "source":{"type":"string","description":"取得元。既定は all"},
                    "limit":{"type":"integer","description":"件数の上限。既定 20"}
                },
                "required":["query"]
            }
        },
        {
            "name":"info",
            "description":"パッケージの詳細と版一覧を返す。",
            "inputSchema":{
                "type":"object",
                "properties":{
                    "package":{"type":"string"},
                    "source":{"type":"string"},
                    "version":{"type":"string","description":"versionCode か versionName。既定 latest"}
                },
                "required":["package"]
            }
        },
        {
            "name":"versions",
            "description":"パッケージの版一覧を返す。",
            "inputSchema":{
                "type":"object",
                "properties":{
                    "package":{"type":"string"},
                    "source":{"type":"string"},
                    "limit":{"type":"integer","description":"件数の上限。既定 20"}
                },
                "required":["package"]
            }
        },
        {
            "name":"download",
            "description":"APK を取得して保存先のパスを返す。",
            "inputSchema":{
                "type":"object",
                "properties":{
                    "package":{"type":"string"},
                    "source":{"type":"string"},
                    "version":{"type":"string"},
                    "out":{"type":"string","description":"保存先ディレクトリ。既定 ."},
                    "dry_run":{"type":"boolean"}
                },
                "required":["package"]
            }
        },
        {
            "name":"sources",
            "description":"利用できる取得元を返す。",
            "inputSchema":{"type":"object","properties":{}}
        },
        {
            "name":"doctor",
            "description":"疎通と設定を確認する。",
            "inputSchema":{"type":"object","properties":{}}
        }
    ])
}

fn call_tool(req: &Value, id: Value) -> Value {
    let params = req.get("params").cloned().unwrap_or(Value::Null);
    let name = params.get("name").and_then(|n| n.as_str()).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));

    let result = match name {
        "search" => {
            let q = str_of(&args, "query");
            if q.trim().is_empty() {
                Err("query が空です".to_string())
            } else {
                let source = {
                    let s = str_of(&args, "source");
                    if s.is_empty() { "all".to_string() } else { s }
                };
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                do_search(&q, &source, limit)
            }
        }
        "info" => {
            let pkg = str_of(&args, "package");
            if pkg.is_empty() {
                Err("package が空です".to_string())
            } else {
                do_info(&pkg, &arg_source(&args), &arg_version(&args))
            }
        }
        "versions" => {
            let pkg = str_of(&args, "package");
            if pkg.is_empty() {
                Err("package が空です".to_string())
            } else {
                let limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize;
                do_versions(&pkg, &arg_source(&args), limit)
            }
        }
        "download" => {
            let pkg = str_of(&args, "package");
            if pkg.is_empty() {
                Err("package が空です".to_string())
            } else {
                let dry = args.get("dry_run").and_then(|v| v.as_bool()).unwrap_or(false);
                do_download(
                    &pkg,
                    &arg_source(&args),
                    &arg_version(&args),
                    &str_or(&args, "out", "."),
                    dry,
                )
            }
        }
        "sources" => Ok(json!([
            {"source":"fdroid","available":true},
            {"source":"izzy","available":true},
            {"source":"aptoide","available":true},
            {"source":"apkpure","available":false,"note":"403 により停止中"},
            {"source":"play","available":false,"note":"認証トークンが必要なため未対応"}
        ])),
        "doctor" => do_doctor(),
        _ => Err(format!("未知のツール: {name}")),
    };

    match result {
        Ok(v) => json!({"jsonrpc":"2.0","id":id,
            "result":{"content":[{"type":"text","text":v.to_string()}]}}),
        Err(e) => json!({"jsonrpc":"2.0","id":id,
            "result":{"content":[{"type":"text","text":e}],"isError":true}}),
    }
}

fn do_search(query: &str, source: &str, limit: usize) -> Result<Value, String> {
    let mut all: Vec<serde_json::Value> = Vec::new();
    let sources: Vec<&str> = match source {
        "fdroid" => vec!["fdroid"],
        "izzy" => vec!["izzy"],
        "aptoide" => vec!["aptoide"],
        "apkpure" => return Err("apkpure は 403 により停止中です".into()),
        "play" => return Err("play は未対応です。認証トークンが必要です".into()),
        "all" => vec!["fdroid", "izzy", "aptoide"],
        other => return Err(format!("未知の取得元: {other}")),
    };
    let mut errors = Vec::new();
    for s in sources {
        let r = match s {
            "fdroid" | "izzy" => crate::fdroid::search(s, query, limit, false)
                .map(|entries| {
                    entries
                        .iter()
                        .map(|e| {
                            serde_json::json!({
                                "source": s,
                                "package": e.package,
                                "name": e.name,
                                "summary": e.summary,
                                "version_name": e.version_name,
                                "version_code": e.version_code,
                                "size": e.size,
                                "license": e.license,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .map_err(|e| e.message()),
            "aptoide" => crate::aptoide::search(query, limit, false)
                .map(|apps| {
                    apps.iter()
                        .map(|a| serde_json::to_value(a).unwrap_or(serde_json::Value::Null))
                        .collect::<Vec<_>>()
                })
                .map_err(|e| e.message()),
            _ => Ok(Vec::new()),
        };
        match r {
            Ok(mut v) => all.append(&mut v),
            Err(e) => errors.push(format!("{s}: {e}")),
        }
    }
    if all.is_empty() {
        return Err(if errors.is_empty() {
            "該当なし".to_string()
        } else {
            errors.join(" / ")
        });
    }
    if limit > 0 && all.len() > limit {
        all.truncate(limit);
    }
    serde_json::to_value(all).map_err(|e| e.to_string())
}

fn do_info(pkg: &str, source: &str, version: &str) -> Result<Value, String> {
    let mut items: Vec<crate::model::App> = Vec::new();
    let sources: Vec<&str> = match source {
        "fdroid" => vec!["fdroid"],
        "izzy" => vec!["izzy"],
        "aptoide" => vec!["aptoide"],
        "all" => vec!["fdroid", "izzy", "aptoide"],
        other => return Err(format!("未知の取得元: {other}")),
    };
    for s in sources {
        match s {
            "fdroid" | "izzy" => {
                if let Ok(Some(p)) = crate::fdroid::lookup(s, pkg, false) {
                    match p.to_app_for(version) {
                        Some(app) => items.push(app),
                        None => return Err(format!("{pkg} に版 {version} がありません")),
                    }
                }
            }
            "aptoide" => {
                if let Ok(v) = crate::aptoide::version_of(pkg, version) {
                    items.extend(v);
                }
            }
            _ => {}
        }
    }
    if items.is_empty() {
        return Err(format!("{pkg} が見つかりません"));
    }
    serde_json::to_value(items).map_err(|e| e.to_string())
}

fn do_versions(pkg: &str, source: &str, limit: usize) -> Result<Value, String> {
    let sources: Vec<&str> = match source {
        "fdroid" => vec!["fdroid"],
        "izzy" => vec!["izzy"],
        "aptoide" => vec!["aptoide"],
        "all" => vec!["fdroid", "izzy", "aptoide"],
        other => return Err(format!("未知の取得元: {other}")),
    };
    let mut rows: Vec<Value> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    for s in sources {
        match s {
            "fdroid" | "izzy" => match crate::fdroid::lookup(s, pkg, false) {
                Ok(Some(p)) => {
                    for v in &p.versions {
                        rows.push(json!({
                            "source": s,
                            "version_name": v.version_name,
                            "version_code": v.version_code,
                            "size": v.size,
                            "added": crate::http::unix_ms_to_date(v.added_ms),
                            "sha256": v.sha256,
                        }));
                    }
                }
                Ok(None) => errors.push(format!("{s}: {pkg} が索引にありません")),
                Err(e) => errors.push(format!("{s}: {}", e.message())),
            },
            "aptoide" => match crate::aptoide::versions(pkg, limit.max(1) * 5) {
                Ok(apps) => {
                    for a in apps {
                        rows.push(json!({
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
        return Err(errors.join(" / "));
    }
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }
    Ok(json!(rows))
}

fn do_download(pkg: &str, source: &str, version: &str, out: &str, dry: bool) -> Result<Value, String> {
    let asset = crate::resolve_asset(pkg, source, version, false).map_err(|(_, m)| m)?;
    let dl = crate::download::Options {
        out_dir: std::path::PathBuf::from(out),
        dry_run: dry,
        progress: crate::download::Progress::Off,
        no_verify: false,
    };
    let path = crate::download::download(&asset, &dl)?;
    Ok(json!({
        "package": pkg,
        "file": path.display().to_string(),
        "size": asset.size,
        "sha256": asset.sha256,
        "md5": asset.md5,
        "url": asset.url
    }))
}

fn do_doctor() -> Result<Value, String> {
    let mut rows = Vec::new();
    for (name, url) in [
        ("fdroid", crate::fdroid::FDROID.index_url),
        ("izzy", crate::fdroid::IZZY.index_url),
    ] {
        match crate::http::get_with(url, &[("Accept", "application/json")]) {
            Ok((status, body)) => rows.push(json!({"check":name,"ok":true,
                "detail":format!("HTTP {status} / {} bytes", body.len())})),
            Err(e) => rows.push(json!({"check":name,"ok":false,"detail":e.message()})),
        }
    }
    Ok(json!(rows))
}

fn str_of(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

fn str_or(v: &Value, key: &str, fallback: &str) -> String {
    let s = str_of(v, key);
    if s.is_empty() { fallback.to_string() } else { s }
}

fn arg_source(args: &Value) -> String {
    str_or(args, "source", "all")
}

fn arg_version(args: &Value) -> String {
    str_or(args, "version", "latest")
}
