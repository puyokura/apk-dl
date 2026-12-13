use crate::fsutil;
use crate::http;
use crate::model::{App, Asset};
use crate::state;
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fmt::Display;

/// F-Droid 形式（index-v2）のリポジトリ。
#[derive(Debug, Clone, Copy)]
pub struct Repo {
    pub name: &'static str,
    pub index: &'static str,
    pub base: &'static str,
    pub cache_key: &'static str,
}

pub const F_DROID: Repo = Repo {
    name: "fdroid",
    index: "https://f-droid.org/repo/index-v2.json",
    base: "https://f-droid.org/repo",
    cache_key: "fdroid-index-v2.json",
};

pub const IZZY: Repo = Repo {
    name: "izzy",
    index: "https://apt.izzysoft.de/fdroid/repo/index-v2.json",
    base: "https://apt.izzysoft.de/fdroid/repo",
    cache_key: "izzy-index-v2.json",
};

pub const ARCHIVE: Repo = Repo {
    name: "archive",
    index: "https://f-droid.org/archive/index-v2.json",
    base: "https://f-droid.org/archive",
    cache_key: "fdroid-archive-index-v2.json",
};

pub const GUARDIAN: Repo = Repo {
    name: "guardian",
    index: "https://guardianproject.info/fdroid/repo/index-v2.json",
    base: "https://guardianproject.info/fdroid/repo",
    cache_key: "guardian-index-v2.json",
};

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
    pub signer: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub name: String,
    pub summary: String,
    pub description: String,
    pub license: String,
    pub source_code: String,
    pub issue_tracker: String,
    pub web_site: String,
    pub categories: Vec<String>,
    pub versions: Vec<Version>,
    /// 取得元の base URL。先頭が公式、以降がミラー。
    pub bases: Vec<String>,
    /// 取得元の名前。表示に使う。
    pub repo_name: &'static str,
}

impl Package {
    pub fn latest(&self) -> Option<&Version> {
        self.versions
            .iter()
            .max_by_key(|v| (v.version_code, v.added_ms))
    }

    pub fn version(&self, want: &str) -> Option<&Version> {
        let trimmed = want.trim();
        if trimmed.is_empty() || trimmed == "latest" {
            return self.latest();
        }
        if let Ok(code) = trimmed.parse::<i64>() {
            if let Some(found) = self.versions.iter().find(|v| v.version_code == code) {
                return Some(found);
            }
        }
        self.versions.iter().find(|v| v.version_name == trimmed)
    }

    pub fn to_app(&self, package: &str, version: &Version) -> App {
        App {
            source: self.repo_name.to_string(),
            package: package.to_string(),
            name: self.name.clone(),
            version_name: version.version_name.clone(),
            version_code: version.version_code,
            size: version.size,
            updated: http::unix_ms_to_date(version.added_ms),
            summary: self.summary.clone(),
            description: self.description.clone(),
            license: self.license.clone(),
            source_code: self.source_code.clone(),
            issue_tracker: self.issue_tracker.clone(),
            web_site: self.web_site.clone(),
            categories: self.categories.clone(),
            sha256: version.sha256.clone(),
            signature: version.signer.first().cloned().unwrap_or_default(),
            min_sdk: version.min_sdk,
            target_sdk: version.target_sdk,
            last_updated: http::unix_ms_to_date(version.added_ms),
            rating: None,
            developer: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Meta {
    pub package: String,
    pub name: String,
    pub summary: String,
    pub license: String,
    pub source_code: String,
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
    pub updated_ms: i64,
}

#[derive(Deserialize, Default, Clone)]
struct RawPkg {
    #[serde(default)]
    metadata: Option<RawMeta>,
    #[serde(default)]
    versions: Option<HashMap<String, RawVer>>,
}

#[derive(Deserialize, Default, Clone)]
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

#[derive(Deserialize, Default, Clone)]
struct RawVer {
    #[serde(default)]
    added: Option<i64>,
    #[serde(default)]
    file: Option<RawFile>,
    #[serde(default)]
    manifest: Option<RawManifest>,
}

#[derive(Deserialize, Default, Clone)]
struct RawFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Deserialize, Default, Clone)]
struct RawManifest {
    #[serde(default, rename = "versionName")]
    version_name: Option<String>,
    #[serde(default, rename = "versionCode")]
    version_code: Option<i64>,
    #[serde(default, rename = "usesSdk")]
    uses_sdk: Option<RawSdk>,
    #[serde(default)]
    signer: Option<RawSigner>,
}

#[derive(Deserialize, Default, Clone)]
struct RawSdk {
    #[serde(default, rename = "minSdkVersion")]
    min: Option<i64>,
    #[serde(default, rename = "targetSdkVersion")]
    target: Option<i64>,
}

#[derive(Deserialize, Default, Clone)]
struct RawSigner {
    #[serde(default)]
    sha256: Option<Vec<String>>,
}

fn locale_text(value: &Option<Value>) -> String {
    let raw = match value {
        Some(raw) => raw,
        None => return String::new(),
    };
    if let Some(text) = raw.as_str() {
        return text.to_string();
    }
    let map = match raw.as_object() {
        Some(map) => map,
        None => return String::new(),
    };
    for key in ["en-US", "en-GB", "en"] {
        if let Some(text) = map.get(key).and_then(|v| v.as_str()) {
            return text.to_string();
        }
    }
    map.values()
        .find_map(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

fn collect_versions(node: &RawPkg) -> Vec<Version> {
    let versions = match &node.versions {
        Some(versions) => versions,
        None => return Vec::new(),
    };
    let mut out: Vec<Version> = versions
        .iter()
        .map(|(sha, ver)| {
            let file = ver.file.clone().unwrap_or_default();
            let manifest = ver.manifest.clone().unwrap_or_default();
            let sdk = manifest.uses_sdk.clone().unwrap_or_default();
            Version {
                sha256: file.sha256.unwrap_or_else(|| sha.clone()),
                file_name: file.name.unwrap_or_default(),
                size: file.size.unwrap_or(0),
                version_name: manifest.version_name.unwrap_or_default(),
                version_code: manifest.version_code.unwrap_or(0),
                added_ms: ver.added.unwrap_or(0),
                min_sdk: sdk.min,
                target_sdk: sdk.target,
                signer: manifest
                    .signer
                    .unwrap_or_default()
                    .sha256
                    .unwrap_or_default(),
            }
        })
        .collect();
    out.sort_by(|a, b| {
        b.version_code
            .cmp(&a.version_code)
            .then(b.added_ms.cmp(&a.added_ms))
    });
    out
}

fn fetch_index(repo: &Repo, force: bool) -> Result<Vec<u8>, String> {
    let key = repo.cache_key;
    if !force {
        if let Some(body) = state::cache_get(key) {
            if !body.is_empty() {
                return Ok(body);
            }
        }
    }
    let response = http::get(repo.index).map_err(|e| e.message())?;
    if response.status != 200 {
        return Err(format!(
            "索引の取得に失敗しました: HTTP {}",
            response.status
        ));
    }
    let _ = state::cache_put(key, &response.body);
    Ok(response.body)
}

fn parse(raw: &[u8], base: &str) -> Result<(HashMap<String, RawPkg>, Vec<String>), String> {
    #[derive(Deserialize)]
    struct Root {
        #[serde(default)]
        packages: HashMap<String, RawPkg>,
        #[serde(default)]
        repo: Option<RawRepo>,
    }
    #[derive(Deserialize, Default)]
    struct RawRepo {
        #[serde(default)]
        mirrors: Vec<RawMirror>,
    }
    #[derive(Deserialize, Default)]
    struct RawMirror {
        #[serde(default)]
        url: String,
        #[serde(default)]
        is_primary: bool,
    }
    let root: Root =
        serde_json::from_slice(raw).map_err(|e| format!("索引を解釈できません: {e}"))?;

    // 公式を先頭に、HTTPS のミラーを 3 件まで。onion は使わない。
    let mut bases = vec![base.to_string()];
    if let Some(repo) = &root.repo {
        let candidates: Vec<&RawMirror> = repo
            .mirrors
            .iter()
            .filter(|m| !m.is_primary && m.url.starts_with("https://") && !m.url.contains(".onion"))
            .collect();
        for mirror in candidates.into_iter().take(3) {
            let base = mirror.url.trim_end_matches('/').to_string();
            if !bases.contains(&base) {
                bases.push(base);
            }
        }
    }
    Ok((root.packages, bases))
}

/// パッケージを引く。見つからないときは Ok(None)。版が空なら Err。
pub fn lookup(repo: &Repo, package: &str, force: bool) -> Result<Option<Package>, String> {
    let raw = fetch_index(repo, force)?;
    let (packages, bases) = parse(&raw, repo.base)?;
    match packages.get(package) {
        Some(node) => package_from(node, &bases, repo.name).map(Some),
        None => Ok(None),
    }
}

fn package_from(
    node: &RawPkg,
    bases: &[String],
    repo_name: &'static str,
) -> Result<Package, String> {
    let versions = collect_versions(node);
    if versions.is_empty() {
        return Err("版の情報がありません".to_string());
    }
    let meta = node.metadata.clone().unwrap_or_default();
    Ok(Package {
        name: locale_text(&meta.name),
        summary: locale_text(&meta.summary),
        description: locale_text(&meta.description),
        license: meta.license.unwrap_or_default(),
        source_code: meta.source_code.unwrap_or_default(),
        issue_tracker: meta.issue_tracker.unwrap_or_default(),
        web_site: meta.web_site.unwrap_or_default(),
        categories: meta.categories.unwrap_or_default(),
        versions,
        bases: bases.to_vec(),
        repo_name,
    })
}

pub fn search(repo: &Repo, query: &str, limit: usize, force: bool) -> Result<Vec<Meta>, String> {
    let raw = fetch_index(repo, force)?;
    let (packages, _) = parse(&raw, repo.base)?;
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Ok(Vec::new());
    }
    let mut hits: Vec<(u8, Meta)> = Vec::new();
    for (package, node) in &packages {
        let meta = node.metadata.clone().unwrap_or_default();
        let name = locale_text(&meta.name);
        let summary = locale_text(&meta.summary);
        let rank = rank_of(package, &name, &needle);
        if rank == 9 {
            continue;
        }
        let versions = collect_versions(node);
        let latest = match versions.first() {
            Some(version) => version,
            None => continue,
        };
        hits.push((
            rank,
            Meta {
                package: package.clone(),
                name,
                summary,
                license: meta.license.unwrap_or_default(),
                source_code: meta.source_code.unwrap_or_default(),
                version_name: latest.version_name.clone(),
                version_code: latest.version_code,
                size: latest.size,
                updated_ms: meta.last_updated.unwrap_or(latest.added_ms),
            },
        ));
    }
    hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
    Ok(hits
        .into_iter()
        .take(limit)
        .map(|(_, entry)| entry)
        .collect())
}

fn rank_of(package: &str, name: &str, needle: &str) -> u8 {
    let package = package.to_lowercase();
    let name = name.to_lowercase();
    if package == needle || name == needle {
        0
    } else if package.starts_with(needle) || name.starts_with(needle) {
        1
    } else if package.contains(needle) {
        2
    } else if name.contains(needle) {
        3
    } else {
        9
    }
}

pub fn asset(package: &Package, version: &Version) -> Asset {
    let file_name = version.file_name.trim_start_matches('/').to_string();
    let mut urls = package
        .bases
        .iter()
        .map(|base| format!("{base}/{file_name}"));
    let url = urls
        .next()
        .unwrap_or_else(|| format!("{}/{}", F_DROID.base, file_name));
    Asset {
        url,
        alt_urls: urls.collect(),
        file_name: fsutil::safe_filename(&file_name),
        size: version.size,
        sha256: version.sha256.clone(),
        sha1: String::new(),
        md5: String::new(),
    }
}

impl Display for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name)
    }
}
