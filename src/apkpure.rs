//! APKPure の protobuf API。検索・詳細・版一覧・配布 URL の解決を行う。
//!
//! すべて GET。必須ヘッダは User-Agent・X-Sv・X-Cv の 3 本で、`hl` を常に付ける。
//! `hl` を欠くと 403 になる。

use crate::fsutil;
use crate::http::Request;
use crate::model::{App, Asset};
use crate::wire::{self, Reader};
use serde_json::Value;

const API_BASE: &str = "https://api.pureapk.com/m/v3";
const USER_AGENT: &str = "APKPure/3.20.82 (Aegon)";
const CLIENT_VERSION: &str = "3208237";
const SDK: &str = "34";
const LANG: &str = "en";

#[derive(Debug, Clone)]
pub struct Version {
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
    pub sha1: String,
    pub asset_type: String,
    pub url: String,
    pub file_name: String,
}

#[derive(Debug, Clone)]
pub struct Package {
    pub package: String,
    pub title: String,
    pub developer: String,
    pub category: String,
    pub description: String,
    pub whatsnew: String,
    pub signature: String,
    pub rating: Option<f64>,
    pub updated: String,
    pub permissions: Vec<String>,
    pub latest: Option<Version>,
    pub versions: Vec<Version>,
}

impl Package {
    pub fn to_app(&self, version: Option<&Version>) -> App {
        let chosen = version.or(self.latest.as_ref());
        App {
            source: "apkpure".to_string(),
            package: self.package.clone(),
            name: self.title.clone(),
            version_name: chosen.map(|v| v.version_name.clone()).unwrap_or_default(),
            version_code: chosen.map(|v| v.version_code).unwrap_or(0),
            size: chosen.map(|v| v.size).unwrap_or(0),
            updated: self.updated.clone(),
            summary: String::new(),
            description: self.description.clone(),
            license: String::new(),
            source_code: String::new(),
            issue_tracker: String::new(),
            web_site: String::new(),
            categories: if self.category.is_empty() {
                Vec::new()
            } else {
                vec![self.category.clone()]
            },
            sha256: String::new(),
            signature: self.signature.clone(),
            min_sdk: None,
            target_sdk: None,
            last_updated: self.updated.clone(),
            rating: self.rating,
            developer: self.developer.clone(),
        }
    }
}

fn api_url(command: &str, params: &[(&str, &str)]) -> String {
    let mut query = String::new();
    let mut has_lang = false;
    for (key, value) in params {
        if *key == "hl" {
            has_lang = true;
        }
        if !query.is_empty() {
            query.push('&');
        }
        query.push_str(key);
        query.push('=');
        query.push_str(&urlencode(value));
    }
    if !has_lang {
        if !query.is_empty() {
            query.push('&');
        }
        query.push_str("hl=");
        query.push_str(LANG);
    }
    format!("{API_BASE}/{command}?{query}")
}

fn urlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn fetch_body(command: &str, params: &[(&str, &str)]) -> Result<Vec<u8>, String> {
    let url = api_url(command, params);
    let request = Request::get(&url)
        .header("User-Agent", USER_AGENT)
        .header("X-Sv", SDK)
        .header("X-Cv", CLIENT_VERSION);
    let response = request.send().map_err(|e| e.message())?;
    if response.status != 200 {
        return Err(format!("APKPure が HTTP {} を返しました", response.status));
    }
    Ok(response.body)
}

/// 404 と 400 を「該当なし」として扱う。それ以外の失敗はエラー。
fn fetch_body_opt(command: &str, params: &[(&str, &str)]) -> Result<Option<Vec<u8>>, String> {
    let url = api_url(command, params);
    let request = Request::get(&url)
        .header("User-Agent", USER_AGENT)
        .header("X-Sv", SDK)
        .header("X-Cv", CLIENT_VERSION);
    match request.send_allow_error() {
        Ok(response) => {
            if response.status == 200 {
                Ok(Some(response.body))
            } else if response.status == 400 || response.status == 404 {
                Ok(None)
            } else {
                Err(format!("APKPure が HTTP {} を返しました", response.status))
            }
        }
        Err(e) => Err(e.message()),
    }
}

fn parse_wrapper(body: &[u8]) -> Result<Reader<'_>, String> {
    let mut top = Reader::new(body);
    while !top.done() {
        let (field, wire) = match top.next_tag() {
            Some(tag) => tag,
            None => break,
        };
        if field == 1 && wire == wire::WIRE_LENGTH {
            if let Some(payload) = top.sub() {
                return Ok(payload);
            }
            break;
        }
        if top.skip(wire).is_none() {
            break;
        }
    }
    Err("応答に Payload がありません".to_string())
}

fn take(reader: &mut Reader) -> String {
    match reader.bytes() {
        Some(raw) => String::from_utf8_lossy(raw).to_string(),
        None => String::new(),
    }
}

/// AppDetailInfo を読む。
fn read_app_detail(reader: &mut Reader) -> Option<Package> {
    let mut package = Package {
        package: String::new(),
        title: String::new(),
        developer: String::new(),
        category: String::new(),
        description: String::new(),
        whatsnew: String::new(),
        signature: String::new(),
        rating: None,
        updated: String::new(),
        permissions: Vec::new(),
        latest: None,
        versions: Vec::new(),
    };
    let mut detail_version_code: i64 = 0;
    let mut detail_version_name = String::new();
    while !reader.done() {
        let (field, wire) = reader.next_tag()?;
        match (field, wire) {
            (1, wire::WIRE_LENGTH) => package.title = take(reader),
            (4, wire::WIRE_LENGTH) => package.package = take(reader),
            (5, wire::WIRE_LENGTH) => {
                detail_version_code = take(reader).parse().unwrap_or(0);
            }
            (6, wire::WIRE_LENGTH) => {
                detail_version_name = take(reader);
            }
            (7, wire::WIRE_LENGTH) => package.signature = take(reader),
            (9, wire::WIRE_LENGTH) => package.description = take(reader),
            (11, wire::WIRE_LENGTH) => package.whatsnew = take(reader),
            (13, wire::WIRE_LENGTH) => package.developer = take(reader),
            (23, wire::WIRE_FIXED64) => {
                let raw = reader.take_raw(8)?;
                let bytes: [u8; 8] = raw.try_into().ok()?;
                package.rating = Some(f64::from_bits(u64::from_le_bytes(bytes)));
            }
            (24, wire::WIRE_LENGTH) => {
                if let Some(mut asset) = reader.sub() {
                    let version = read_asset(&mut asset);
                    package.latest = Some(version);
                }
            }
            (31, wire::WIRE_LENGTH) => package.category = take(reader),
            (32, wire::WIRE_LENGTH) => package.permissions.push(take(reader)),
            (36, wire::WIRE_LENGTH) => package.updated = take(reader),
            _ => {
                reader.skip(wire)?;
            }
        }
    }
    if package.package.is_empty() {
        return None;
    }
    // 詳細応答の versionCode / versionName は asset と別フィールドで来る。
    // asset に値があればそちらを優先し、無ければ詳細側の値を使う。
    if let Some(latest) = package.latest.as_mut() {
        if latest.version_name.is_empty() {
            latest.version_name = detail_version_name.clone();
        }
        if latest.version_code == 0 {
            latest.version_code = detail_version_code;
        }
    }
    Some(package)
}

fn read_asset(reader: &mut Reader) -> Version {
    let mut version = Version {
        version_name: String::new(),
        version_code: 0,
        size: 0,
        sha1: String::new(),
        asset_type: String::new(),
        url: String::new(),
        file_name: String::new(),
    };
    while !reader.done() {
        let tag = match reader.next_tag() {
            Some(tag) => tag,
            None => break,
        };
        let (field, wire) = tag;
        match (field, wire) {
            (1, wire::WIRE_LENGTH) => {
                let _ = take(reader);
            }
            (2, wire::WIRE_LENGTH) => version.file_name = take(reader),
            (3, wire::WIRE_LENGTH) => version.sha1 = take(reader),
            (4, wire::WIRE_VARINT) => {
                if let Some(value) = reader.varint() {
                    version.size = value;
                }
            }
            (5, wire::WIRE_VARINT) => {
                let _ = reader.varint();
            }
            (8, wire::WIRE_LENGTH) => version.asset_type = take(reader),
            (9, wire::WIRE_LENGTH) => version.url = take(reader),
            _ => {
                if reader.skip(wire).is_none() {
                    break;
                }
            }
        }
    }
    // asset の field 2 はアプリ表示名で拡張子を持たない。
    // 保存名は URL の `_fn` を base64 復号したものを使う。
    version.file_name = match filename_from_url(&version.url) {
        Some(name) => name,
        None => version.file_name,
    };
    version
}

pub fn filename_from_url(url: &str) -> Option<String> {
    let query_start = url.find("?_fn=")?;
    let encoded = &url[query_start + 5..];
    let end = encoded.find('&').unwrap_or(encoded.len());
    let decoded = crate::codec::base64_decode(&encoded[..end])?;
    let name = String::from_utf8_lossy(&decoded).to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

pub fn detail(package: &str) -> Result<Option<Package>, String> {
    let body = match fetch_body_opt("app/detail", &[("package_name", package)])? {
        Some(body) => body,
        None => return Ok(None),
    };
    let mut payload = parse_wrapper(&body)?;
    while !payload.done() {
        let (field, wire) = match payload.next_tag() {
            Some(tag) => tag,
            None => break,
        };
        if field == 10 && wire == wire::WIRE_LENGTH {
            if let Some(mut item) = payload.sub() {
                return Ok(read_app_detail(&mut item));
            }
            break;
        }
        if payload.skip(wire).is_none() {
            break;
        }
    }
    Ok(None)
}

/// 版一覧。この API はページングしない（1 回で全件）。
pub fn versions(package: &str) -> Result<Vec<Version>, String> {
    let body = fetch_body("cms/app_version", &[("package_name", package)])?;
    let mut payload = parse_wrapper(&body)?;
    let mut out = Vec::new();
    while !payload.done() {
        let (field, wire) = match payload.next_tag() {
            Some(tag) => tag,
            None => break,
        };
        if field != 7 || wire != wire::WIRE_LENGTH {
            if payload.skip(wire).is_none() {
                break;
            }
            continue;
        }
        let mut cms = match payload.sub() {
            Some(reader) => reader,
            None => break,
        };
        while !cms.done() {
            let (list_field, list_wire) = match cms.next_tag() {
                Some(tag) => tag,
                None => break,
            };
            if list_field != 2 || list_wire != wire::WIRE_LENGTH {
                if cms.skip(list_wire).is_none() {
                    break;
                }
                continue;
            }
            let mut entry = match cms.sub() {
                Some(reader) => reader,
                None => continue,
            };
            // CmsList -> field3 (CmsItemList) -> field2 (AppDetailInfo)
            let mut found: Option<Version> = None;
            while !entry.done() {
                let (f, w) = match entry.next_tag() {
                    Some(tag) => tag,
                    None => break,
                };
                if f != 3 || w != wire::WIRE_LENGTH {
                    if entry.skip(w).is_none() {
                        break;
                    }
                    continue;
                }
                if let Some(mut cms_item) = entry.sub() {
                    while !cms_item.done() {
                        let (cf, cw) = match cms_item.next_tag() {
                            Some(tag) => tag,
                            None => break,
                        };
                        if cf == 2 && cw == wire::WIRE_LENGTH {
                            if let Some(mut app) = cms_item.sub() {
                                if let Some(detail) = read_app_detail(&mut app) {
                                    if let Some(latest) = detail.latest {
                                        found = Some(latest);
                                    }
                                }
                            }
                            continue;
                        }
                        if cms_item.skip(cw).is_none() {
                            break;
                        }
                    }
                }
            }
            if let Some(version) = found {
                if !version.url.is_empty() {
                    out.push(version);
                }
            }
        }
    }
    out.sort_by_key(|v| std::cmp::Reverse(v.version_code));
    Ok(out)
}

pub fn search(query: &str, limit: usize, page: usize) -> Result<Vec<App>, String> {
    let page_text = page.to_string();
    let body = fetch_body(
        "cms/search_query",
        &[("key", query), ("page", page_text.as_str())],
    )?;
    let payload = parse_wrapper(&body)?;
    let apps = apps_from_cms(payload);
    if limit > 0 && apps.len() > limit {
        return Ok(apps.into_iter().take(limit).collect());
    }
    Ok(apps)
}

fn apps_from_cms(mut payload: Reader) -> Vec<App> {
    let mut out = Vec::new();
    while !payload.done() {
        let (field, wire) = match payload.next_tag() {
            Some(tag) => tag,
            None => break,
        };
        if field != 7 || wire != wire::WIRE_LENGTH {
            if payload.skip(wire).is_none() {
                break;
            }
            continue;
        }
        let mut cms = match payload.sub() {
            Some(reader) => reader,
            None => break,
        };
        while !cms.done() {
            let (list_field, list_wire) = match cms.next_tag() {
                Some(tag) => tag,
                None => break,
            };
            if list_field != 2 || list_wire != wire::WIRE_LENGTH {
                if cms.skip(list_wire).is_none() {
                    break;
                }
                continue;
            }
            let mut entry = match cms.sub() {
                Some(reader) => reader,
                None => continue,
            };
            if let Some(app) = app_from_card(&mut entry) {
                if !app.package.is_empty() {
                    out.push(app);
                }
            }
        }
    }
    out
}

/// 検索の CmsList は field3 -> field16 -> field2 が JSON 文字列。
fn app_from_card(reader: &mut Reader) -> Option<App> {
    let mut json_text: Option<String> = None;
    while !reader.done() {
        let (field, wire) = reader.next_tag()?;
        if field != 3 || wire != wire::WIRE_LENGTH {
            reader.skip(wire)?;
            continue;
        }
        let mut f3 = reader.sub()?;
        while !f3.done() {
            let (inner, inner_wire) = f3.next_tag()?;
            if inner != 16 || inner_wire != wire::WIRE_LENGTH {
                if f3.skip(inner_wire).is_none() {
                    break;
                }
                continue;
            }
            if let Some(mut holder) = f3.sub() {
                while !holder.done() {
                    let (leaf_field, leaf_wire) = match holder.next_tag() {
                        Some(tag) => tag,
                        None => break,
                    };
                    if leaf_field == 2 && leaf_wire == wire::WIRE_LENGTH {
                        json_text = holder
                            .bytes()
                            .map(|raw| String::from_utf8_lossy(raw).to_string());
                        break;
                    }
                    if holder.skip(leaf_wire).is_none() {
                        break;
                    }
                }
            }
            if json_text.is_some() {
                break;
            }
        }
        if json_text.is_some() {
            break;
        }
    }
    let text = json_text?;
    let card: Value = serde_json::from_str(&text).ok()?;
    let rows = card.get("data")?.as_array()?;
    let first = rows.first()?;
    let package = first.get("packageName")?.as_str()?.to_string();
    let size = first
        .get("asset")
        .and_then(|a| a.get("size"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0) as u64;
    let version_code = first
        .get("versionCode")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    Some(App {
        source: "apkpure".to_string(),
        package,
        name: first
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        version_name: first
            .get("versionName")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        version_code,
        size,
        updated: first
            .get("updateDate")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        summary: first
            .get("descriptionShort")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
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
        rating: first.get("commentScoreStars").and_then(|v| v.as_f64()),
        developer: first
            .get("developer")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    })
}

pub fn asset(version: &Version) -> Asset {
    let name = if version.file_name.is_empty() {
        crate::fsutil::safe_filename(&format!("{}.apk", version.sha1))
    } else {
        fsutil::safe_filename(&version.file_name)
    };
    Asset {
        url: version.url.clone(),
        alt_urls: Vec::new(),
        file_name: name,
        size: version.size,
        sha256: String::new(),
        sha1: version.sha1.clone(),
        md5: String::new(),
    }
}
