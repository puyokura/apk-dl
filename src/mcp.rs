use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;

const PROTOCOL: &str = "2024-11-05";

pub fn serve() -> Result<i32, (i32, String)> {
    let (tx, rx) = channel::<String>();
    let writer = Writer::start(rx, tx.clone());
    let (done_tx, done_rx) = channel::<()>();
    let active = Arc::new(AtomicUsize::new(0));

    let stdin = io::stdin();
    let mut reader = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        let read = reader
            .read_line(&mut line)
            .map_err(|e| (5, format!("標準入力を読めません: {e}")))?;
        if read == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(trimmed) {
            Ok(value) => value,
            Err(e) => {
                writer.send(json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {"code": -32700, "message": format!("JSON を解釈できません: {e}")}
                }));
                continue;
            }
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let method = request.get("method").and_then(|m| m.as_str()).unwrap_or("");

        if id.is_null() && method.starts_with("notifications/") {
            continue;
        }

        match method {
            "initialize" => writer.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": PROTOCOL,
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "apk-dl", "version": env!("CARGO_PKG_VERSION")}
                }
            })),
            "tools/list" => writer.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {"tools": tools()}
            })),
            "tools/call" => {
                let sender = tx.clone();
                let owned = request.clone();
                let active = active.clone();
                let done = done_tx.clone();
                active.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let reply = call_tool(&owned, id);
                    let _ = sender.send(reply.to_string());
                    active.fetch_sub(1, Ordering::SeqCst);
                    let _ = done.send(());
                });
            }
            "ping" => writer.send(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
            other => writer.send(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {"code": -32601, "message": format!("未対応のメソッドです: {other}")}
            })),
        }
    }
    // 入力が閉じても、走行中のツール呼び出しは応答を書き終えるまで待つ。
    while active.load(Ordering::SeqCst) > 0 {
        if done_rx
            .recv_timeout(std::time::Duration::from_secs(120))
            .is_err()
        {
            break;
        }
    }
    writer.shutdown();
    Ok(0)
}

struct Writer {
    tx: Sender<String>,
    keepalive: Sender<String>,
}

impl Writer {
    fn start(rx: std::sync::mpsc::Receiver<String>, tx: Sender<String>) -> Self {
        let keepalive = tx.clone();
        std::thread::spawn(move || {
            let out = io::stdout();
            let mut lock = out.lock();
            for line in rx {
                if writeln!(lock, "{line}").is_err() {
                    break;
                }
                if lock.flush().is_err() {
                    break;
                }
            }
        });
        Writer { tx, keepalive }
    }

    fn send(&self, value: Value) {
        let _ = self.tx.send(value.to_string());
    }

    fn shutdown(mut self) {
        drop(std::mem::replace(&mut self.keepalive, self.tx.clone()));
        drop(self.tx);
    }
}

fn tools() -> Value {
    json!([
        {
            "name": "search",
            "description": "アプリを検索する。source は apkpure (既定)、fdroid、all。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "limit": {"type": "integer"},
                    "source": {"type": "string"}
                },
                "required": ["query"]
            }
        },
        {
            "name": "info",
            "description": "アプリの詳細を返す。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": {"type": "string"},
                    "version": {"type": "string"},
                    "source": {"type": "string"}
                },
                "required": ["package"]
            }
        },
        {
            "name": "versions",
            "description": "版の一覧を返す。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": {"type": "string"},
                    "limit": {"type": "integer"},
                    "source": {"type": "string"}
                },
                "required": ["package"]
            }
        },
        {
            "name": "download",
            "description": "APK を取得して保存先を返す。packages で複数指定できる。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": {"type": "string"},
                    "packages": {"type": "array", "items": {"type": "string"}},
                    "version": {"type": "string"},
                    "source": {"type": "string"},
                    "out": {"type": "string"}
                },
                "required": ["package"]
            }
        },
        {
            "name": "sources",
            "description": "取得元の一覧を返す。",
            "inputSchema": {"type": "object", "properties": {}}
        }
    ])
}

fn call_tool(request: &Value, id: Value) -> Value {
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));

    let result = match name {
        "sources" => Ok(json!([
            {"source": "apkpure", "kind": "protobuf"},
            {"source": "all", "kind": "both"},
            {"source": "fdroid", "kind": "index-v2"},
            {"source": "aptoide", "kind": "json"},
            {"source": "izzy", "kind": "index-v2"},
            {"source": "archive", "kind": "index-v2"},
            {"source": "guardian", "kind": "index-v2"}
        ])),
        "search" => run_search(&args),
        "info" => run_info(&args),
        "versions" => run_versions(&args),
        "download" => run_download(&args),
        other => Err(format!("不明なツールです: {other}")),
    };

    match result {
        Ok(value) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"content": [{"type": "text", "text": value.to_string()}]}
        }),
        Err(message) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"content": [{"type": "text", "text": message}], "isError": true}
        }),
    }
}

fn text_of(args: &Value, key: &str) -> String {
    args.get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn source_of(args: &Value) -> String {
    let raw = text_of(args, "source");
    if raw.is_empty() {
        "apkpure".to_string()
    } else {
        raw
    }
}

fn number_of(args: &Value, key: &str, fallback: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(fallback)
}

fn fdroid_repo(source: &str) -> crate::fdroid::Repo {
    match source {
        "izzy" => crate::fdroid::IZZY,
        "archive" => crate::fdroid::ARCHIVE,
        "guardian" => crate::fdroid::GUARDIAN,
        _ => crate::fdroid::F_DROID,
    }
}

fn run_search(args: &Value) -> Result<Value, String> {
    let query = text_of(args, "query");
    if query.trim().is_empty() {
        return Err("query が空です".to_string());
    }
    let limit = number_of(args, "limit", 20);
    let source = source_of(args);
    let mut rows: Vec<Value> = Vec::new();
    if source != "fdroid" {
        let apps = crate::apkpure::search(&query, limit, 1)?;
        rows = serde_json::to_value(apps)
            .map_err(|e| e.to_string())?
            .as_array()
            .cloned()
            .unwrap_or_default();
    }
    if source != "apkpure" && (limit == 0 || rows.len() < limit) {
        let want = if limit == 0 {
            usize::MAX
        } else {
            limit - rows.len()
        };
        let metas = crate::fdroid::search(&fdroid_repo(&source), &query, want, false)?;
        let known: Vec<String> = rows
            .iter()
            .filter_map(|row| row["package"].as_str().map(|v| v.to_string()))
            .collect();
        for meta in metas {
            if known.contains(&meta.package) {
                continue;
            }
            rows.push(json!({
                "source": "fdroid",
                "package": meta.package,
                "name": meta.name,
                "summary": meta.summary,
                "version_name": meta.version_name,
                "version_code": meta.version_code,
                "size": meta.size,
            }));
        }
    }
    if source == "aptoide" || source == "all" {
        let want = if limit == 0 {
            usize::MAX
        } else {
            limit.saturating_sub(rows.len())
        };
        if want > 0 {
            let known: Vec<String> = rows
                .iter()
                .filter_map(|row| row["package"].as_str().map(|v| v.to_string()))
                .collect();
            for app in crate::aptoide::search(&query, want)? {
                if known.contains(&app.package) {
                    continue;
                }
                rows.push(serde_json::to_value(app).map_err(|e| e.to_string())?);
            }
        }
    }
    if limit > 0 && rows.len() > limit {
        rows.truncate(limit);
    }
    Ok(Value::Array(rows))
}

fn apkpure_info_value(package: &str, version: &str) -> Result<Option<Value>, String> {
    let detail = match crate::apkpure::detail(package)? {
        Some(detail) => detail,
        None => return Ok(None),
    };
    let chosen = if version == "latest" {
        None
    } else if let Ok(code) = version.parse::<i64>() {
        detail.versions.iter().find(|v| v.version_code == code)
    } else {
        detail.versions.iter().find(|v| v.version_name == version)
    };
    let app = detail.to_app(chosen);
    Ok(Some(serde_json::to_value(&app).map_err(|e| e.to_string())?))
}

fn fdroid_info_value(source: &str, package: &str, version: &str) -> Result<Option<Value>, String> {
    let found = match crate::fdroid::lookup(&fdroid_repo(source), package, false)? {
        Some(found) => found,
        None => return Ok(None),
    };
    let selected = found
        .version(version)
        .ok_or_else(|| format!("{package} に版 {version} はありません"))?;
    let app = found.to_app(package, selected);
    Ok(Some(serde_json::to_value(&app).map_err(|e| e.to_string())?))
}

fn aptoide_info_value(package: &str, version: &str) -> Result<Option<Value>, String> {
    let entry = match crate::aptoide::lookup(package)? {
        Some(entry) => entry,
        None => return Ok(None),
    };
    if version != "latest" {
        return Err("aptoide は版指定の取得に対応していません".to_string());
    }
    Ok(Some(
        serde_json::to_value(entry.to_app()).map_err(|e| e.to_string())?,
    ))
}

fn aptoide_version_rows(package: &str, limit: usize) -> Result<Vec<Value>, String> {
    let rows = crate::aptoide::versions(package, limit)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "source": "aptoide",
                "version_name": row.version_name,
                "version_code": row.version_code,
                "size": row.size,
            })
        })
        .collect())
}

fn aptoide_asset_value(
    package: &str,
    version: &str,
) -> Result<Option<crate::model::Asset>, String> {
    let entry = match crate::aptoide::lookup(package)? {
        Some(entry) => entry,
        None => return Ok(None),
    };
    if version != "latest" {
        return Err("aptoide は版指定の取得に対応していません".to_string());
    }
    Ok(Some(crate::aptoide::asset(&entry)))
}

fn run_info(args: &Value) -> Result<Value, String> {
    let package = text_of(args, "package");
    if package.is_empty() {
        return Err("package が空です".to_string());
    }
    let source = source_of(args);
    let version = {
        let raw = text_of(args, "version");
        if raw.is_empty() {
            "latest".to_string()
        } else {
            raw
        }
    };
    match source.as_str() {
        "apkpure" => apkpure_info_value(&package, &version)?
            .ok_or_else(|| format!("{package} は apkpure にありません")),
        "fdroid" | "izzy" | "archive" | "guardian" => {
            fdroid_info_value(&source, &package, &version)?
                .ok_or_else(|| format!("{package} は fdroid にありません"))
        }
        "aptoide" => aptoide_info_value(&package, &version)?
            .ok_or_else(|| format!("{package} は aptoide にありません")),
        _ => match apkpure_info_value(&package, &version)? {
            Some(value) => Ok(value),
            None => match fdroid_info_value(&source, &package, &version)? {
                Some(value) => Ok(value),
                None => aptoide_info_value(&package, &version)?
                    .ok_or_else(|| format!("{package} はどの取得元にもありません")),
            },
        },
    }
}

fn apkpure_version_rows(package: &str) -> Result<Vec<Value>, String> {
    let versions = crate::apkpure::versions(package)?;
    Ok(versions
        .into_iter()
        .map(|version| {
            json!({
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

fn fdroid_version_rows(source: &str, package: &str) -> Result<Vec<Value>, String> {
    let found = match crate::fdroid::lookup(&fdroid_repo(source), package, false)? {
        Some(found) => found,
        None => return Ok(Vec::new()),
    };
    Ok(found
        .versions
        .iter()
        .map(|version| {
            json!({
                "source": "fdroid",
                "version_name": version.version_name,
                "version_code": version.version_code,
                "size": version.size,
                "added": crate::http::unix_ms_to_date(version.added_ms),
            })
        })
        .collect())
}

fn run_versions(args: &Value) -> Result<Value, String> {
    let package = text_of(args, "package");
    if package.is_empty() {
        return Err("package が空です".to_string());
    }
    let limit = number_of(args, "limit", 20);
    let source = source_of(args);
    let mut rows = match source.as_str() {
        "fdroid" | "izzy" | "archive" | "guardian" => fdroid_version_rows(&source, &package)?,
        "apkpure" => apkpure_version_rows(&package)?,
        "aptoide" => aptoide_version_rows(&package, limit)?,
        _ => {
            let mut rows = apkpure_version_rows(&package)?;
            if rows.is_empty() {
                rows = fdroid_version_rows(&source, &package)?;
            }
            if rows.is_empty() {
                rows = aptoide_version_rows(&package, limit)?;
            }
            rows
        }
    };
    if rows.is_empty() {
        return Err(format!("{package} の版が取得できません"));
    }
    rows.truncate(limit);
    Ok(Value::Array(rows))
}

fn apkpure_asset_value(
    package: &str,
    version: &str,
) -> Result<Option<crate::model::Asset>, String> {
    let detail = match crate::apkpure::detail(package)? {
        Some(detail) => detail,
        None => return Ok(None),
    };
    let chosen = if version == "latest" {
        detail
            .latest
            .clone()
            .ok_or_else(|| format!("{package} に配布物がありません"))?
    } else if let Ok(code) = version.parse::<i64>() {
        detail
            .versions
            .iter()
            .find(|v| v.version_code == code)
            .cloned()
            .ok_or_else(|| format!("{package} に版 {code} はありません"))?
    } else {
        detail
            .versions
            .iter()
            .find(|v| v.version_name == version)
            .cloned()
            .ok_or_else(|| format!("{package} に版 {version} はありません"))?
    };
    Ok(Some(crate::apkpure::asset(&chosen)))
}

fn fdroid_asset_value(
    source: &str,
    package: &str,
    version: &str,
) -> Result<Option<crate::model::Asset>, String> {
    let found = match crate::fdroid::lookup(&fdroid_repo(source), package, false)? {
        Some(found) => found,
        None => return Ok(None),
    };
    let selected = found
        .version(version)
        .ok_or_else(|| format!("{package} に版 {version} はありません"))?;
    Ok(Some(crate::fdroid::asset(&found, selected)))
}

fn run_download(args: &Value) -> Result<Value, String> {
    let mut packages: Vec<String> = Vec::new();
    if let Some(rows) = args.get("packages").and_then(|v| v.as_array()) {
        for row in rows {
            if let Some(name) = row.as_str() {
                if !name.trim().is_empty() {
                    packages.push(name.to_string());
                }
            }
        }
    }
    if packages.is_empty() {
        let single = text_of(args, "package");
        if single.is_empty() {
            return Err("package が空です".to_string());
        }
        packages.push(single);
    }
    let source = source_of(args);
    let version = {
        let raw = text_of(args, "version");
        if raw.is_empty() {
            "latest".to_string()
        } else {
            raw
        }
    };
    let out = {
        let raw = text_of(args, "out");
        if raw.is_empty() {
            ".".to_string()
        } else {
            raw
        }
    };
    let options = crate::download::Options {
        out_dir: std::path::PathBuf::from(out),
        dry_run: false,
        verify: true,
    };

    let mut results: Vec<Value> = Vec::new();
    let mut failures: Vec<String> = Vec::new();
    for package in &packages {
        let asset = match source.as_str() {
            "apkpure" => apkpure_asset_value(package, &version)?
                .ok_or_else(|| format!("{package} は apkpure にありません")),
            "fdroid" | "izzy" | "archive" | "guardian" => {
                fdroid_asset_value(&source, package, &version)?
                    .ok_or_else(|| format!("{package} は fdroid にありません"))
            }
            "aptoide" => aptoide_asset_value(package, &version)?
                .ok_or_else(|| format!("{package} は aptoide にありません")),
            _ => match apkpure_asset_value(package, &version)? {
                Some(asset) => Ok(asset),
                None => match fdroid_asset_value(&source, package, &version)? {
                    Some(asset) => Ok(asset),
                    None => aptoide_asset_value(package, &version)?
                        .ok_or_else(|| format!("{package} はどの取得元にもありません")),
                },
            },
        };
        match asset {
            Ok(asset) => match crate::download::download(&asset, &options) {
                Ok(path) => results.push(json!({
                    "package": package,
                    "file": path.display().to_string(),
                    "size": asset.size,
                    "sha1": asset.sha1,
                    "sha256": asset.sha256,
                    "url": asset.url,
                })),
                Err(message) => failures.push(format!("{package}: {message}")),
            },
            Err(message) => failures.push(message),
        }
    }
    if !failures.is_empty() {
        return Err(failures.join(" / "));
    }
    Ok(json!({"downloads": results}))
}
