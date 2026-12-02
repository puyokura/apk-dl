use sha2::{Digest, Sha256};
use std::time::Duration;

pub const UA: &str = "apk-dl/0.1 (+https://f-droid.org)";
pub const TIMEOUT_SECS: u64 = 30;

#[derive(Debug)]
pub enum FetchError {
    /// 403 / 429。当該ホストへの送信は止める。
    Refused(String),
    Status(u16, String),
    Network(String),
    Decode(String),
}

impl FetchError {
    pub fn message(&self) -> String {
        match self {
            FetchError::Refused(m) => m.clone(),
            FetchError::Status(c, m) => format!("HTTP {c}: {m}"),
            FetchError::Network(m) => format!("接続失敗: {m}"),
            FetchError::Decode(m) => format!("応答を解釈できません: {m}"),
        }
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(TIMEOUT_SECS))
        .user_agent(UA)
        .build()
}

pub fn get_bytes(url: &str) -> Result<Vec<u8>, FetchError> {
    let resp = agent()
        .get(url)
        .set("Accept", "application/json,*/*")
        .call()
        .map_err(classify)?;
    let mut buf = Vec::new();
    resp.into_reader()
        .read_to_end(&mut buf)
        .map_err(|e| FetchError::Network(e.to_string()))?;
    Ok(buf)
}

pub fn get_with(url: &str, headers: &[(&str, &str)]) -> Result<(u16, Vec<u8>), FetchError> {
    let mut req = agent().get(url);
    for (k, v) in headers {
        req = req.set(k, v);
    }
    let resp = req.call().map_err(classify)?;
    let status = resp.status();
    let mut buf = Vec::new();
    resp.into_reader()
        .read_to_end(&mut buf)
        .map_err(|e| FetchError::Network(e.to_string()))?;
    Ok((status, buf))
}

pub fn get_json(url: &str) -> Result<serde_json::Value, FetchError> {
    let raw = get_bytes(url)?;
    serde_json::from_slice(&raw).map_err(|e| FetchError::Decode(e.to_string()))
}

fn classify(e: ureq::Error) -> FetchError {
    match e {
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            if code == 403 || code == 429 {
                FetchError::Refused(format!(
                    "HTTP {code}: 取得元が送信を拒否しました。このホストへの追加送信は行いません"
                ))
            } else {
                FetchError::Status(code, truncate(&body, 200))
            }
        }
        ureq::Error::Transport(t) => FetchError::Network(t.to_string()),
    }
}

fn truncate(s: &str, n: usize) -> String {
    let t: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        format!("{t}…")
    } else {
        t
    }
}

/// バイト列の SHA-256。索引の同一性判定に使う。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    let d = h.finalize();
    let mut s = String::with_capacity(64);
    for b in d.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

pub fn url_key(url: &str) -> String {
    let mut h = Sha256::new();
    h.update(url.as_bytes());
    let d = h.finalize();
    let hex: String = d.iter().map(|b| format!("{b:02x}")).collect();
    hex[..24].to_string()
}

pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    let mut v = bytes as f64 / (1024.0 * 1024.0);
    let mut unit = "MB";
    for next in ["GB", "TB"] {
        if v < 1024.0 {
            break;
        }
        v /= 1024.0;
        unit = next;
    }
    format!("{v:.2} {unit}")
}

pub fn unix_ms_to_date(ms: i64) -> String {
    let secs = ms / 1000;
    let days = secs / 86400;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
