use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct App {
    pub source: String,
    pub package: String,
    pub name: String,
    pub version_name: String,
    pub version_code: i64,
    pub size: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub updated: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source_code: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub issue_tracker: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub web_site: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_sdk: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_sdk: Option<i64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_updated: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rating: Option<f64>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub developer: String,
}

impl App {
    /// 検索結果の軽量な行から作る。詳細は info で取る。
    pub fn from_meta(source: &str, meta: &crate::fdroid::Meta) -> Self {
        App {
            source: source.to_string(),
            package: meta.package.clone(),
            name: meta.name.clone(),
            version_name: meta.version_name.clone(),
            version_code: meta.version_code,
            size: meta.size,
            updated: crate::http::unix_ms_to_date(meta.updated_ms),
            summary: meta.summary.clone(),
            description: String::new(),
            license: meta.license.clone(),
            source_code: meta.source_code.clone(),
            issue_tracker: String::new(),
            web_site: String::new(),
            categories: Vec::new(),
            sha256: String::new(),
            signature: String::new(),
            min_sdk: None,
            target_sdk: None,
            last_updated: String::new(),
            rating: None,
            developer: String::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Asset {
    pub url: String,
    /// 取得に失敗したときに試す代替 URL。同じファイルを別ホストから取る。
    pub alt_urls: Vec<String>,
    pub file_name: String,
    pub size: u64,
    pub sha256: String,
    pub sha1: String,
    pub md5: String,
}
