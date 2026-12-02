use crate::http::{self, FetchError};
use crate::light::{Entry, LightIndex};
use crate::model::{App, Asset};
use crate::state;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;

pub struct Repo {
    pub name: &'static str,
    pub index_url: &'static str,
    pub base_url: &'static str,
    pub ttl: u64,
}

pub const FDROID: Repo = Repo {
    name: "fdroid",
    index_url: "https://f-droid.org/repo/index-v2.json",
    base_url: "https://f-droid.org/repo",
    ttl: 3600,
};

pub const IZZY: Repo = Repo {
    name: "izzy",
    index_url: "https://apt.izzysoft.de/fdroid/repo/index-v2.json",
    base_url: "https://apt.izzysoft.de/fdroid/repo",
    ttl: 1800,
};

pub fn repo_for(source: &str) -> Option<&'static Repo> {
    match source {
        "fdroid" => Some(&FDROID),
        "izzy" => Some(&IZZY),
        _ => None,
    }
}

#[derive(Debug, Clone)]
pub struct Version {
    pub sha256: String,
    pub file_name: String,
    pub size: u64,
    pub version_name: String,
    pub version_code: i64,
    pub added_ms: i64,
    pub min_sdk: Option<i64>,
    pub target_sdk: Option<i64>,
    pub nativecode: Vec<String>,
    pub permissions: Vec<String>,
    pub signer: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub source: String,
    pub package: String,
    pub name: String,
    pub summary: String,
    pub description: String,
    pub license: String,
    pub source_code: String,
    pub issue_tracker: String,
    pub web_site: String,
    pub categories: Vec<String>,
    pub last_updated_ms: i64,
    pub versions: Vec<Version>,
}

impl Package {
    pub fn latest(&self) -> Option<&Version> {
        self.versions.iter().max_by_key(|v| (v.version_code, v.added_ms))
    }

    pub fn version(&self, want: &str) -> Option<&Version> {
        let w = want.trim();
        if w.is_empty() || w == "latest" {
            return self.latest();
        }
        if let Ok(code) = w.parse::<i64>() {
            if let Some(v) = self.versions.iter().find(|v| v.version_code == code) {
                return Some(v);
            }
        }
        self.versions.iter().find(|v| v.version_name == w)
    }

    /// 指定版のアプリ表現。`latest` 以外で見つからないときは None。
    pub fn to_app_for(&self, want: &str) -> Option<App> {
        let v = self.version(want)?;
        self.to_app(Some(v))
    }

    pub fn to_app(&self, v: Option<&Version>) -> Option<App> {
        let ver = v.or_else(|| self.latest())?;
        let base = match self.source.as_str() {
            "izzy" => &IZZY,
            _ => &FDROID,
        };
        let file_name = ver.file_name.trim_start_matches('/').to_string();
        let url = format!("{}/{}", base.base_url.trim_end_matches('/'), file_name);
        Some(App {
            source: self.source.clone(),
            package: self.package.clone(),
            name: self.name.clone(),
            version_name: ver.version_name.clone(),
            version_code: ver.version_code,
            store: String::new(),
            size: ver.size,
            updated: http::unix_ms_to_date(ver.added_ms),
            developer: String::new(),
            summary: self.summary.clone(),
            license: self.license.clone(),
            source_code: self.source_code.clone(),
            icon: String::new(),
            sha256: ver.sha256.clone(),
            md5: String::new(),
            signature: ver.signer.first().cloned().unwrap_or_default(),
            permissions: ver.permissions.clone(),
            download_url: String::new(),
            url,
            description: self.description.clone(),
            issue_tracker: self.issue_tracker.clone(),
            web_site: self.web_site.clone(),
            categories: self.categories.clone(),
            nativecode: ver.nativecode.clone(),
            last_updated_ms: self.last_updated_ms,
        })
    }
}

// ---- 索引の中間型（未知フィールドは serde が読み飛ばす） ----

#[derive(Deserialize, Default)]
struct RawIndex {
    #[serde(default)]
    packages: HashMap<String, RawPkg>,
}

#[derive(Deserialize, Default)]
struct RawPkg {
    #[serde(default)]
    metadata: Option<RawMeta>,
    #[serde(default)]
    versions: Option<HashMap<String, RawVer>>,
}

#[derive(Deserialize, Default)]
struct RawMeta {
    #[serde(default)]
    name: Option<Value>,
    #[serde(default)]
    summary: Option<Value>,
    #[serde(default)]
    description: Option<Value>,
    #[serde(default)]
    license: Option<String>,
    #[serde(default, rename = "sourceCode")]
    source_code: Option<String>,
    #[serde(default, rename = "issueTracker")]
    issue_tracker: Option<String>,
    #[serde(default, rename = "webSite")]
    web_site: Option<String>,
    #[serde(default)]
    categories: Option<Vec<String>>,
    #[serde(default, rename = "lastUpdated")]
    last_updated: Option<i64>,
}

#[derive(Deserialize, Default)]
struct RawVer {
    #[serde(default)]
    added: Option<i64>,
    #[serde(default)]
    file: Option<RawFile>,
    #[serde(default)]
    manifest: Option<RawManifest>,
}

#[derive(Deserialize, Default)]
struct RawFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Deserialize, Default)]
struct RawManifest {
    #[serde(default, rename = "versionName")]
    version_name: Option<String>,
    #[serde(default, rename = "versionCode")]
    version_code: Option<i64>,
    #[serde(default, rename = "usesSdk")]
    uses_sdk: Option<RawSdk>,
    #[serde(default)]
    nativecode: Option<Vec<String>>,
    #[serde(default, rename = "usesPermission")]
    uses_permission: Option<Vec<RawPerm>>,
    #[serde(default)]
    signer: Option<RawSigner>,
}

#[derive(Deserialize, Default)]
struct RawSdk {
    #[serde(default, rename = "minSdkVersion")]
    min: Option<i64>,
    #[serde(default, rename = "targetSdkVersion")]
    target: Option<i64>,
}

#[derive(Deserialize, Default)]
struct RawPerm {
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize, Default)]
struct RawSigner {
    #[serde(default)]
    sha256: Option<Vec<String>>,
}

fn flat_locale(v: &Value) -> String {
    if let Some(s) = v.as_str() {
        return s.to_string();
    }
    let obj = match v.as_object() {
        Some(o) => o,
        None => return String::new(),
    };
    for key in ["en-US", "en-GB", "en"] {
        if let Some(s) = obj.get(key).and_then(|x| x.as_str()) {
            return s.to_string();
        }
    }
    obj.values().find_map(|x| x.as_str()).unwrap_or("").to_string()
}

fn opt_locale(v: &Option<Value>) -> String {
    v.as_ref().map(flat_locale).unwrap_or_default()
}

/// 1 パッケージ分を軽量索引の行と完全な情報へ変換する。
fn convert(raw: RawPkg, source: &str, pkg: &str) -> (Option<Entry>, Option<Package>) {
    let versions = raw.versions.unwrap_or_default();
    if versions.is_empty() {
        return (None, None);
    }
    let mut vs: Vec<Version> = versions
        .into_iter()
        .map(|(sha, v)| {
            let file = v.file.unwrap_or_default();
            let m = v.manifest.unwrap_or_default();
            let sdk = m.uses_sdk.unwrap_or_default();
            Version {
                sha256: file.sha256.unwrap_or(sha),
                file_name: file.name.unwrap_or_default(),
                size: file.size.unwrap_or(0),
                version_name: m.version_name.unwrap_or_default(),
                version_code: m.version_code.unwrap_or(0),
                added_ms: v.added.unwrap_or(0),
                min_sdk: sdk.min,
                target_sdk: sdk.target,
                nativecode: m.nativecode.unwrap_or_default(),
                permissions: m
                    .uses_permission
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|p| p.name)
                    .collect(),
                signer: m.signer.unwrap_or_default().sha256.unwrap_or_default(),
            }
        })
        .collect();
    vs.sort_by(|a, b| b.version_code.cmp(&a.version_code).then(b.added_ms.cmp(&a.added_ms)));
    let latest = vs[0].clone();

    let meta = raw.metadata.unwrap_or_default();
    let name = opt_locale(&meta.name);
    let summary = opt_locale(&meta.summary);
    let entry = Entry {
        source: source.to_string(),
        package: pkg.to_string(),
        name: name.clone(),
        summary: summary.clone(),
        version_name: latest.version_name.clone(),
        version_code: latest.version_code,
        size: latest.size,
        updated_ms: meta.last_updated.unwrap_or(latest.added_ms),
        license: meta.license.clone().unwrap_or_default(),
        source_code: meta.source_code.clone().unwrap_or_default(),
    };

    let description = opt_locale(&meta.description);
    let package = Package {
        source: source.to_string(),
        package: pkg.to_string(),
        name,
        summary,
        description,
        license: meta.license.unwrap_or_default(),
        source_code: meta.source_code.unwrap_or_default(),
        issue_tracker: meta.issue_tracker.unwrap_or_default(),
        web_site: meta.web_site.unwrap_or_default(),
        categories: meta.categories.unwrap_or_default(),
        last_updated_ms: meta.last_updated.unwrap_or(0),
        versions: vs,
    };

    (Some(entry), Some(package))
}

fn raw_index(source: &str, force: bool) -> Result<Vec<u8>, FetchError> {
    let repo = repo_for(source).ok_or_else(|| FetchError::Decode(format!("未知の取得元: {source}")))?;
    state::cached_fetch(repo.index_url, repo.ttl, force, |u| {
        http::get_bytes(u).map_err(|e| e.message())
    })
    .map_err(FetchError::Network)
}

fn parse(raw: &[u8]) -> Result<RawIndex, FetchError> {
    serde_json::from_slice(raw).map_err(|e| FetchError::Decode(format!("索引 JSON: {e}")))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 検索用の軽量索引。生の索引の指紋が変わったら作り直す。
pub fn light_index(source: &str, force: bool) -> Result<LightIndex, FetchError> {
    let repo = repo_for(source).ok_or_else(|| FetchError::Decode(format!("未知の取得元: {source}")))?;
    let raw = raw_index(source, force)?;
    let cache = state::cache_dir().join(format!("{}-light.json", repo.name));
    let stamp = state::cache_dir().join(format!("{}-light.stamp", repo.name));
    let sig = signature(&raw);

    if !force {
        if let (Ok(c), Ok(s)) = (fs::read_to_string(&cache), fs::read_to_string(&stamp)) {
            if s.trim() == sig {
                if let Ok(idx) = serde_json::from_str::<LightIndex>(&c) {
                    return Ok(idx);
                }
            }
        }
    }

    let parsed = parse(&raw)?;
    let mut entries = Vec::with_capacity(parsed.packages.len());
    for (pkg, node) in parsed.packages {
        if let (Some(e), _) = convert(node, source, &pkg) {
            entries.push(e);
        }
    }
    let idx = LightIndex {
        source: source.to_string(),
        fetched_ms: now_ms(),
        entries,
    };
    if state::ensure_dir(&state::cache_dir()).is_ok() {
        if let Ok(json) = serde_json::to_string(&idx) {
            let tmp = cache.with_extension("tmp");
            if fs::write(&tmp, json.as_bytes()).is_ok() {
                let _ = fs::rename(&tmp, &cache);
                let _ = fs::write(&stamp, &sig);
            }
        }
    }
    Ok(idx)
}

/// 生の索引バイト列の指紋。長さと先頭・末尾の和で足りる。
fn signature(raw: &[u8]) -> String {
    let head = raw.get(..16.min(raw.len())).unwrap_or(&[]);
    let tail = raw.get(raw.len().saturating_sub(16)..).unwrap_or(&[]);
    format!(
        "{}-{}-{}",
        raw.len(),
        head.iter().map(|b| *b as u32).sum::<u32>(),
        tail.iter().map(|b| *b as u32).sum::<u32>()
    )
}

/// 索引からパッケージを 1 件引く。
pub fn lookup(source: &str, package: &str, force: bool) -> Result<Option<Package>, FetchError> {
    let raw = raw_index(source, force)?;
    let parsed = parse(&raw)?;
    for (pkg, node) in parsed.packages {
        if pkg == package {
            let (_, found) = convert(node, source, &pkg);
            return Ok(found);
        }
    }
    Ok(None)
}

/// 名前・パッケージ名・概要の部分一致で検索する。
pub fn search(source: &str, query: &str, limit: usize, force: bool) -> Result<Vec<Entry>, FetchError> {
    let idx = light_index(source, force)?;
    Ok(idx.search(query, limit))
}

pub fn asset_for(pkg: &Package, v: &Version) -> Asset {
    let base = match pkg.source.as_str() {
        "izzy" => &IZZY,
        _ => &FDROID,
    };
    let file_name = v.file_name.trim_start_matches('/').to_string();
    Asset {
        url: format!("{}/{}", base.base_url.trim_end_matches('/'), file_name),
        file_name: crate::fsutil::safe_filename(file_name.rsplit('/').next().unwrap_or(&file_name)),
        size: v.size,
        sha256: v.sha256.clone(),
        md5: String::new(),
    }
}
