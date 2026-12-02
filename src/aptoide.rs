use crate::http::{self, FetchError};
use crate::model::{App, Asset};
use serde_json::Value;

const API: &str = "https://ws75.aptoide.com/api/7";

/// 検索。`exact` のときパッケージ名一致だけを残す。
pub fn search(query: &str, limit: usize, exact: bool) -> Result<Vec<App>, FetchError> {
    let url = format!("{API}/apps/search/query={}/limit={}", enc(query), limit.clamp(1, 200));
    let json = http::get_json(&url)?;
    let list = json
        .get("datalist")
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
        .ok_or_else(|| FetchError::Decode("datalist.list がありません".into()))?;
    let mut out: Vec<App> = list.iter().map(app_from).collect();
    if exact {
        let q = query.to_lowercase();
        out.retain(|a| a.package.to_lowercase() == q);
    }
    Ok(out)
}

/// 複数ストア横断の検索。同じパッケージが複数ストアから出る。
pub fn search_multi(query: &str, limit: usize) -> Result<Vec<App>, FetchError> {
    let url = format!(
        "{API}/listSearchApps/query={}/limit={}",
        enc(query),
        limit.clamp(1, 100)
    );
    let json = http::get_json(&url)?;
    let list = json
        .get("datalist")
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
        .ok_or_else(|| FetchError::Decode("datalist.list がありません".into()))?;
    Ok(list.iter().map(app_from).collect())
}

/// パッケージの全ストア分を返す。`vercode` 指定で版を固定できる。
pub fn app_info(package: &str, vercode: Option<i64>) -> Result<Vec<App>, FetchError> {
    let mut url = format!("{API}/app/get/package_name={}", enc(package));
    if let Some(c) = vercode {
        url.push_str(&format!("/vercode={c}"));
    }
    let json = http::get_json(&url)?;
    if json.get("info").and_then(|i| i.get("status")).and_then(|s| s.as_str()) != Some("OK") {
        let detail = json
            .get("errors")
            .and_then(|e| e.as_array())
            .and_then(|a| a.first())
            .and_then(|e| e.get("description"))
            .and_then(|d| d.as_str())
            .unwrap_or("status が OK ではありません");
        return Err(FetchError::Decode(detail.to_string()));
    }
    let data = json
        .get("nodes")
        .and_then(|n| n.get("meta"))
        .and_then(|m| m.get("data"))
        .ok_or_else(|| FetchError::Decode("nodes.meta.data がありません".into()))?;
    Ok(vec![app_from(data)])
}

/// 版を 1 つ指定して引く。versionCode か versionName。
pub fn version_of(package: &str, want: &str) -> Result<Vec<App>, FetchError> {
    let w = want.trim();
    if w.is_empty() || w == "latest" {
        return app_info(package, None);
    }
    if let Ok(code) = w.parse::<i64>() {
        return app_info(package, Some(code));
    }
    // versionName は版一覧から引いて vercode に直す
    let all = versions(package, 200)?;
    match all.iter().find(|a| a.version_name == w) {
        Some(a) => app_info(package, Some(a.version_code)),
        None => Err(FetchError::Decode(format!("{package} に版 {w} がありません"))),
    }
}

/// 版一覧。`list` をそのまま返す。
pub fn versions(package: &str, limit: usize) -> Result<Vec<App>, FetchError> {
    let url = format!(
        "{API}/listAppVersions/package_name={}/limit={}",
        enc(package),
        limit.clamp(1, 100)
    );
    let json = http::get_json(&url)?;
    let list = json
        .get("list")
        .and_then(|l| l.as_array())
        .ok_or_else(|| FetchError::Decode("list がありません".into()))?;
    Ok(list.iter().map(app_from).collect())
}

pub fn asset_for(app: &App) -> Option<Asset> {
    if app.download_url.is_empty() {
        return None;
    }
    Some(Asset {
        url: app.download_url.clone(),
        file_name: crate::fsutil::safe_filename(&file_name_of(&app.download_url)),
        size: app.size,
        sha256: String::new(),
        md5: app.md5.clone(),
    })
}

fn file_name_of(url: &str) -> String {
    url.split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("download.apk")
        .to_string()
}

fn app_from(v: &Value) -> App {
    let file = v.get("file").unwrap_or(&Value::Null);
    let store = v
        .get("store")
        .and_then(|s| s.get("name"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let sig = file
        .get("signature")
        .and_then(|s| s.get("sha1"))
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let perms = file
        .get("used_permissions")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let real_path = file
        .get("path")
        .and_then(|x| x.as_str())
        .unwrap_or("");

    App {
        source: "aptoide".into(),
        package: v.get("package").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        name: v.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        version_name: file
            .get("vername")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        version_code: file.get("vercode").and_then(|x| x.as_i64()).unwrap_or(0),
        store,
        size: file.get("filesize").and_then(|x| x.as_u64()).unwrap_or(0),
        updated: v.get("updated").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        developer: v
            .get("developer")
            .and_then(|d| d.get("name"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        summary: v
            .get("store")
            .and_then(|s| s.get("appearance"))
            .and_then(|a| a.get("description"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        license: String::new(),
        source_code: real_path.to_string(),
        icon: v.get("icon").and_then(|x| x.as_str()).unwrap_or("").to_string(),
        sha256: String::new(),
        md5: file
            .get("md5sum")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        signature: sig,
        permissions: perms,
        download_url: real_path.to_string(),
    }
}

fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
