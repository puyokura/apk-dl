use serde::{Deserialize, Serialize};

/// 取得元をまたいだ共通のアプリ表現。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct App {
    pub source: String,
    pub package: String,
    pub name: String,
    pub version_name: String,
    pub version_code: i64,
    /// 取得元が持つ配布ストア。F-Droid は空。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub store: String,
    pub size: u64,
    pub updated: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub developer: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub summary: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub license: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub source_code: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// 照合用のダイジェスト。`sha256` か `md5` のどちらかが入る。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub md5: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub signature: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// 取得元が返した実体 URL。空なら取得時に組み立てる。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub download_url: String,
    /// 表示用の実体 URL。
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub issue_tracker: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub web_site: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub categories: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nativecode: Vec<String>,
    pub last_updated_ms: i64,
}

impl App {
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Asset {
    pub url: String,
    pub file_name: String,
    pub size: u64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha256: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub md5: String,
}
