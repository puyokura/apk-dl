use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::sync::mpsc::{channel, Sender};

const PROTOCOL: &str = "2024-11-05";

pub fn serve() -> Result<i32, (i32, String)> {
    let writer = Writer::start();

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
                let sender = writer.sender();
                let owned = request.clone();
                std::thread::spawn(move || {
                    let reply = call_tool(&owned, id);
                    let _ = sender.send(reply.to_string());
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
    writer.shutdown();
    Ok(0)
}

struct Writer {
    tx: Sender<String>,
    /// 送信用の控え。shutdown で drop して出力スレッドを終わらせる。
    keepalive: Sender<String>,
}

impl Writer {
    fn start() -> Self {
        let (tx, rx) = channel::<String>();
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

    fn sender(&self) -> Sender<String> {
        self.tx.clone()
    }

    /// 出力スレッドは join しない。tool 実行スレッドが送信元を保持している間は
    /// join が返らないため、書き込みを済ませてから process ごと終了する。
    fn shutdown(mut self) {
        drop(std::mem::replace(&mut self.keepalive, self.tx.clone()));
        drop(self.tx);
    }
}

fn tools() -> Value {
    json!([
        {
            "name": "search",
            "description": "アプリを検索する。対応する取得元は fdroid。",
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
            "description": "APK を取得して保存先を返す。",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "package": {"type": "string"},
                    "version": {"type": "string"},
                    "source": {"type": "string"},
                    "out": {"type": "string"},
                    "dry_run": {"type": "boolean"}
                },
                "required": ["package"]
            }
        },
        {
            "name": "sources",
            "description": "取得元の一覧を返す。",
            "inputSchema": {"type": "object", "properties": {}}
        },
        {
            "name": "doctor",
            "description": "疎通と保存先を確認する。",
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
            {"source": "fdroid", "kind": "index-v2"},
            {"source": "play", "kind": "dispenser"}
        ])),
        "doctor" => run_doctor(),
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

fn number_of(args: &Value, key: &str, fallback: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(fallback)
}

fn run_search(args: &Value) -> Result<Value, String> {
    let query = text_of(args, "query");
    if query.trim().is_empty() {
        return Err("query が空です".to_string());
    }
    let limit = number_of(args, "limit", 20);
    let source = {
        let raw = text_of(args, "source");
        if raw.is_empty() {
            "fdroid".to_string()
        } else {
            raw
        }
    };
    if source != "fdroid" {
        return Err(format!("{source} の検索は未対応です"));
    }
    let metas = crate::fdroid::search(&query, limit, false)?;
    let rows: Vec<Value> = metas
        .iter()
        .map(|meta| {
            json!({
                "source": "fdroid",
                "package": meta.package,
                "name": meta.name,
                "summary": meta.summary,
                "version_name": meta.version_name,
                "version_code": meta.version_code,
                "size": meta.size,
            })
        })
        .collect();
    Ok(Value::Array(rows))
}

fn run_info(args: &Value) -> Result<Value, String> {
    let package = text_of(args, "package");
    if package.is_empty() {
        return Err("package が空です".to_string());
    }
    let source = {
        let raw = text_of(args, "source");
        if raw.is_empty() {
            "fdroid".to_string()
        } else {
            raw
        }
    };
    let version = {
        let raw = text_of(args, "version");
        if raw.is_empty() {
            "latest".to_string()
        } else {
            raw
        }
    };
    if source != "fdroid" {
        return Err(format!("{source} の詳細取得は CLI を使ってください"));
    }
    let found = crate::fdroid::lookup(&package, false)?;
    let found = found.ok_or_else(|| {
        format!(
            "{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます"
        )
    })?;
    let selected = found
        .version(&version)
        .ok_or_else(|| format!("{package} に版 {version} はありません"))?;
    let app = found.to_app(&package, selected);
    serde_json::to_value(&app).map_err(|e| e.to_string())
}

fn run_versions(args: &Value) -> Result<Value, String> {
    let package = text_of(args, "package");
    if package.is_empty() {
        return Err("package が空です".to_string());
    }
    let limit = number_of(args, "limit", 20);
    let source = {
        let raw = text_of(args, "source");
        if raw.is_empty() {
            "fdroid".to_string()
        } else {
            raw
        }
    };
    if source != "fdroid" {
        return Err(format!("{source} の版一覧は CLI を使ってください"));
    }
    let found = crate::fdroid::lookup(&package, false)?;
    let found = found.ok_or_else(|| {
        format!(
            "{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます"
        )
    })?;
    let mut rows: Vec<Value> = Vec::new();
    for version in &found.versions {
        rows.push(json!({
            "version_name": version.version_name,
            "version_code": version.version_code,
            "size": version.size,
            "sha256": version.sha256,
        }));
    }
    rows.truncate(limit);
    Ok(Value::Array(rows))
}

fn run_download(args: &Value) -> Result<Value, String> {
    let package = text_of(args, "package");
    if package.is_empty() {
        return Err("package が空です".to_string());
    }
    let source = {
        let raw = text_of(args, "source");
        if raw.is_empty() {
            "fdroid".to_string()
        } else {
            raw
        }
    };
    if source != "fdroid" {
        return Err(format!("{source} の取得は CLI を使ってください"));
    }
    let version = {
        let raw = text_of(args, "version");
        if raw.is_empty() {
            "latest".to_string()
        } else {
            raw
        }
    };
    let found = crate::fdroid::lookup(&package, false)?;
    let found = found.ok_or_else(|| {
        format!(
            "{package} は F-Droid の索引にありません。URL を入手した場合は download で保存できます"
        )
    })?;
    let selected = found
        .version(&version)
        .ok_or_else(|| format!("{package} に版 {version} はありません"))?;
    let asset = crate::fdroid::asset(&found, selected);
    let out = {
        let raw = text_of(args, "out");
        if raw.is_empty() {
            ".".to_string()
        } else {
            raw
        }
    };
    let dry_run = args
        .get("dry_run")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let options = crate::download::Options {
        out_dir: std::path::PathBuf::from(out),
        dry_run,
        verify: true,
    };
    let path = crate::download::download(&asset, &options)?;
    Ok(json!({
        "package": package,
        "file": path.display().to_string(),
        "size": asset.size,
        "sha256": asset.sha256,
        "url": asset.url,
        "dry_run": dry_run,
    }))
}

fn run_doctor() -> Result<Value, String> {
    let state_dir = crate::state::state_dir();
    let cache_ok = crate::state::ensure_dir(&crate::state::cache_dir()).is_ok();
    let mut rows = vec![json!({
        "check": "state",
        "ok": true,
        "detail": state_dir.display().to_string()
    })];
    rows.push(json!({
        "check": "cache",
        "ok": cache_ok,
        "detail": crate::state::cache_dir().display().to_string()
    }));
    match crate::http::get(crate::fdroid::REPO_INDEX) {
        Ok(response) => rows.push(json!({
            "check": "fdroid",
            "ok": response.status == 200,
            "detail": format!("HTTP {} / {} bytes", response.status, response.body.len())
        })),
        Err(error) => rows.push(json!({
            "check": "fdroid",
            "ok": false,
            "detail": error.message()
        })),
    }
    Ok(Value::Array(rows))
}
