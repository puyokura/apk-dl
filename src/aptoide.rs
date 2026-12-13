//! Aptoide の公開 API。検索・詳細・版一覧・配布 URL を扱う。認証は要らない。

use crate::http;
use crate::model::{App, Asset};
use serde_json::Value;

const API: &str = "https://ws75.aptoide.com/api/7";
const USER_AGENT: &str = concat!("apk-dl/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct Entry {
    pub package: String,
    pub name: String,
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
    pub md5: String,
    pub url: String,
    pub developer: String,
}

impl Entry {
    pub fn to_app(&self) -> App {
        App {
            source: "aptoide".to_string(),
            package: self.package.clone(),
            name: self.name.clone(),
            version_name: self.version_name.clone(),
            version_code: self.version_code,
            size: self.size,
            updated: String::new(),
            summary: String::new(),
            description: String::new(),
            license: String::new(),
            source_code: String::new(),
            issue_tracker: String::new(),
            web_site: String::new(),
            categories: Vec::new(),
            sha256: String::new(),
            signature: String::new(),
            min_sdk: None,
            target_sdk: None,
            last_updated: String::new(),
            rating: None,
            developer: self.developer.clone(),
        }
    }
}

fn fetch(url: &str) -> Result<Value, String> {
    let response = http::Request::get(url)
        .header("User-Agent", USER_AGENT)
        .header("Accept", "application/json")
        .send()
        .map_err(|e| e.message())?;
    if response.status != 200 {
        return Err(format!("Aptoide が HTTP {} を返しました", response.status));
    }
    serde_json::from_slice(&response.body).map_err(|e| format!("応答を解釈できません: {e}"))
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn entry_of(item: &Value) -> Option<Entry> {
    let file = item.get("file")?;
    let package = text(item, "package");
    if package.is_empty() {
        return None;
    }
    let version_code = file
        .get("vercode")
        .and_then(|v| v.as_i64())
        .or_else(|| {
            file.get("vercode")
                .and_then(|v| v.as_str())
                .and_then(|v| v.parse().ok())
        })
        .unwrap_or(0);
    let size = file.get("filesize").and_then(|v| v.as_u64()).unwrap_or(0);
    Some(Entry {
        package,
        name: text(item, "name"),
        version_name: text(file, "vername"),
        version_code,
        size,
        md5: text(file, "md5sum"),
        url: text(file, "path"),
        developer: text(item, "uname"),
    })
}

fn list_of(payload: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    if let Some(rows) = payload
        .get("datalist")
        .and_then(|d| d.get("list"))
        .and_then(|l| l.as_array())
    {
        out.extend(rows.iter().cloned());
    }
    if let Some(rows) = payload.get("list").and_then(|l| l.as_array()) {
        out.extend(rows.iter().cloned());
    }
    out
}

pub fn search(query: &str, limit: usize) -> Result<Vec<App>, String> {
    let encoded = urlencode(query);
    let url = format!("{API}/apps/search?query={encoded}&limit={limit}");
    let payload = fetch(&url)?;
    let mut out = Vec::new();
    for item in list_of(&payload) {
        if let Some(entry) = entry_of(&item) {
            out.push(entry.to_app());
        }
        if limit > 0 && out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

fn urlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// パッケージ名をそのまま検索し、完全一致の項目だけを返す。
pub fn lookup(package: &str) -> Result<Option<Entry>, String> {
    let encoded = urlencode(package);
    let url = format!("{API}/apps/search?query={encoded}&limit=20");
    let payload = fetch(&url)?;
    for item in list_of(&payload) {
        if let Some(entry) = entry_of(&item) {
            if entry.package == package {
                return Ok(Some(entry));
            }
        }
    }
    Ok(None)
}

#[derive(Debug, Clone)]
pub struct VersionRow {
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
}

pub fn versions(package: &str, limit: usize) -> Result<Vec<VersionRow>, String> {
    let encoded = urlencode(package);
    let url = format!("{API}/listAppVersions?package_name={encoded}&limit={limit}");
    let payload = fetch(&url)?;
    let mut out = Vec::new();
    for item in list_of(&payload) {
        let file = match item.get("file") {
            Some(file) => file,
            None => continue,
        };
        let version_code = file.get("vercode").and_then(|v| v.as_i64()).unwrap_or(0);
        out.push(VersionRow {
            version_name: text(file, "vername"),
            version_code,
            size: file.get("filesize").and_then(|v| v.as_u64()).unwrap_or(0),
        });
        if limit > 0 && out.len() >= limit {
            break;
        }
    }
    if out.is_empty() {
        return Err(format!("{package} の版が取得できません"));
    }
    Ok(out)
}

pub fn asset(entry: &Entry) -> Asset {
    let name = entry
        .url
        .rsplit('/')
        .next()
        .filter(|v| !v.is_empty())
        .map(|v| v.to_string())
        .unwrap_or_else(|| format!("{}.apk", entry.package));
    Asset {
        url: entry.url.clone(),
        alt_urls: Vec::new(),
        file_name: crate::fsutil::safe_filename(&name),
        size: entry.size,
        sha256: String::new(),
        sha1: String::new(),
        md5: entry.md5.clone(),
    }
}
