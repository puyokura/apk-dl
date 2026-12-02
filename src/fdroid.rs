use crate::http::{self, FetchError};
use crate::model::{App, Asset};
use crate::state;
use serde_json::Value;
use std::collections::BTreeMap;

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
        self.versions
            .iter()
            .max_by_key(|v| (v.version_code, v.added_ms))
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

    /// 指定版のアプリ表現。`want` が `latest` 以外で見つからないときは None。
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
            name: loc(&self.name),
            version_name: ver.version_name.clone(),
            version_code: ver.version_code,
            store: String::new(),
            size: ver.size,
            updated: http::unix_ms_to_date(ver.added_ms),
            developer: String::new(),
            summary: loc(&self.summary),
            license: self.license.clone(),
            source_code: self.source_code.clone(),
            icon: String::new(),
            sha256: ver.sha256.clone(),
            md5: String::new(),
            signature: ver.signer.first().cloned().unwrap_or_default(),
            permissions: ver.permissions.clone(),
            download_url: String::new(),
        })
    }
}

fn loc(v: &str) -> String {
    if let Some(rest) = v.strip_prefix('\u{1}') {
        let (tag, text) = rest.split_once('\u{1}').unwrap_or(("", ""));
        if tag == "en-US" || tag == "en" {
            return text.to_string();
        }
        return text.to_string();
    }
    v.to_string()
}

/// 索引 JSON を取得し、パッケージ名 → Package の索引に展開する。
///
/// 索引はパッケージを全部持つため、検索はここから行う。
pub fn load_index(source: &str, force: bool) -> Result<BTreeMap<String, Package>, FetchError> {
    let repo = repo_for(source).ok_or_else(|| FetchError::Decode(format!("未知の取得元: {source}")))?;
    let raw = state::cached_fetch(repo.index_url, repo.ttl, force, |u| {
        http::get_bytes(u).map_err(|e| e.message())
    })
    .map_err(FetchError::Network)?;

    let json: Value = serde_json::from_slice(&raw)
        .map_err(|e| FetchError::Decode(format!("索引 JSON: {e}")))?;
    let packages = json
        .get("packages")
        .and_then(|v| v.as_object())
        .ok_or_else(|| FetchError::Decode("索引に packages がありません".into()))?;

    let mut out = BTreeMap::new();
    for (pkg, node) in packages {
        let meta = node.get("metadata");
        let versions = match node.get("versions").and_then(|v| v.as_object()) {
            Some(v) => v,
            None => continue,
        };

        let mut vs = Vec::new();
        for (sha, v) in versions {
            let file = match v.get("file") {
                Some(f) => f,
                None => continue,
            };
            let manifest = v.get("manifest");
            let version_name = manifest
                .and_then(|m| m.get("versionName"))
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string();
            let version_code = manifest
                .and_then(|m| m.get("versionCode"))
                .and_then(|x| x.as_i64())
                .unwrap_or(0);
            let min_sdk = manifest
                .and_then(|m| m.get("usesSdk"))
                .and_then(|s| s.get("minSdkVersion"))
                .and_then(|x| x.as_i64());
            let target_sdk = manifest
                .and_then(|m| m.get("usesSdk"))
                .and_then(|s| s.get("targetSdkVersion"))
                .and_then(|x| x.as_i64());
            let nativecode = manifest
                .and_then(|m| m.get("nativecode"))
                .and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();
            let permissions = manifest
                .and_then(|m| m.get("usesPermission"))
                .and_then(|x| x.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|p| p.get("name").and_then(|n| n.as_str()).map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            let signer = manifest
                .and_then(|m| m.get("signer"))
                .and_then(|s| s.get("sha256"))
                .and_then(|x| x.as_array())
                .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
                .unwrap_or_default();

            vs.push(Version {
                sha256: file
                    .get("sha256")
                    .and_then(|x| x.as_str())
                    .map(String::from)
                    .unwrap_or_else(|| sha.clone()),
                file_name: file
                    .get("name")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                size: file.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
                version_name,
                version_code,
                added_ms: v.get("added").and_then(|x| x.as_i64()).unwrap_or(0),
                min_sdk,
                target_sdk,
                nativecode,
                permissions,
                signer,
            });
        }
        if vs.is_empty() {
            continue;
        }
        vs.sort_by(|a, b| b.version_code.cmp(&a.version_code).then(b.added_ms.cmp(&a.added_ms)));

        let m = |k: &str| {
            meta.and_then(|mm| mm.get(k))
                .map(flat_locale)
                .unwrap_or_default()
        };
        let categories = meta
            .and_then(|mm| mm.get("categories"))
            .and_then(|x| x.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect())
            .unwrap_or_default();

        out.insert(
            pkg.clone(),
            Package {
                source: source.to_string(),
                package: pkg.clone(),
                name: m("name"),
                summary: m("summary"),
                description: m("description"),
                license: m("license"),
                source_code: m("sourceCode"),
                issue_tracker: m("issueTracker"),
                web_site: m("webSite"),
                categories,
                last_updated_ms: meta
                    .and_then(|mm| mm.get("lastUpdated"))
                    .and_then(|x| x.as_i64())
                    .unwrap_or(0),
                versions: vs,
            },
        );
    }
    Ok(out)
}

/// ロケール辞書から英語を優先して 1 つ取り、表示用に平坦化する。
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
    obj.values()
        .find_map(|x| x.as_str())
        .unwrap_or("")
        .to_string()
}

/// 索引からパッケージを 1 件引く。見つからなければ None。
pub fn lookup(source: &str, package: &str, force: bool) -> Result<Option<Package>, FetchError> {
    let index = load_index(source, force)?;
    Ok(index.get(package).cloned())
}

/// 索引から名前・パッケージ名の部分一致で検索する。
pub fn search(source: &str, query: &str, limit: usize, force: bool) -> Result<Vec<Package>, FetchError> {
    let index = load_index(source, force)?;
    let q = query.to_lowercase();
    let mut hits: Vec<Package> = index
        .values()
        .filter(|p| {
            p.package.to_lowercase().contains(&q)
                || p.name.to_lowercase().contains(&q)
                || p.summary.to_lowercase().contains(&q)
        })
        .cloned()
        .collect();
    hits.sort_by(|a, b| {
        rank(a, &q)
            .cmp(&rank(b, &q))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    if limit > 0 && hits.len() > limit {
        hits.truncate(limit);
    }
    Ok(hits)
}

fn rank(p: &Package, q: &str) -> u8 {
    let pkg = p.package.to_lowercase();
    let name = p.name.to_lowercase();
    if pkg == q || name == q {
        0
    } else if pkg.starts_with(q) || name.starts_with(q) {
        1
    } else if pkg.contains(q) {
        2
    } else if name.contains(q) {
        3
    } else {
        4
    }
}

pub fn asset_for(pkg: &Package, v: &Version) -> Asset {
    let base = match pkg.source.as_str() {
        "izzy" => &IZZY,
        _ => &FDROID,
    };
    let file_name = v.file_name.trim_start_matches('/').to_string();
    let _ = &pkg.package;
    Asset {
        url: format!("{}/{}", base.base_url.trim_end_matches('/'), file_name),
        file_name: crate::fsutil::safe_filename(
            &file_name
                .rsplit('/')
                .next()
                .unwrap_or(&file_name)
                .to_string(),
        ),
        size: v.size,
        sha256: v.sha256.clone(),
        md5: String::new(),
    }
}
