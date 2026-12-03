use std::time::Duration;

pub const USER_AGENT: &str = concat!("apk-dl/", env!("CARGO_PKG_VERSION"));

#[derive(Debug)]
pub enum HttpError {
    /// 403・429。当該ホストへの追加送信は行わない。
    Refused(u16, String),
    Status(u16, String, String),
    Transport(String),
}

impl HttpError {
    pub fn message(&self) -> String {
        match self {
            HttpError::Refused(code, url) => {
                format!("HTTP {code}: 送信を拒否されました。以後このホストへ送信しません ({url})")
            }
            HttpError::Status(code, url, body) => {
                let brief: String = body.chars().take(120).collect();
                format!("HTTP {code}: {url} {brief}")
            }
            HttpError::Transport(m) => format!("接続に失敗しました: {m}"),
        }
    }
}

pub fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
}

#[derive(Debug, Clone)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(String, String)>,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Request {
            url: url.into(),
            headers: Vec::new(),
        }
    }

    pub fn send(&self) -> Result<Response, HttpError> {
        let agent = agent();
        let mut req = agent.get(&self.url);
        for (key, value) in &self.headers {
            req = req.set(key, value);
        }
        let resp = req.call().map_err(|e| classify(e, &self.url))?;
        let status = resp.status();
        let content_type = resp.header("Content-Type").unwrap_or_default().to_string();
        let mut buf = Vec::new();
        resp.into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| HttpError::Transport(e.to_string()))?;
        Ok(Response {
            status,
            content_type,
            body: buf,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

impl Response {}

fn classify(e: ureq::Error, url: &str) -> HttpError {
    match e {
        ureq::Error::Status(code, resp) => {
            if code == 403 || code == 429 {
                return HttpError::Refused(code, url.to_string());
            }
            let body = resp.into_string().unwrap_or_default();
            HttpError::Status(code, url.to_string(), body)
        }
        ureq::Error::Transport(t) => HttpError::Transport(t.to_string()),
    }
}

pub fn get(url: &str) -> Result<Response, HttpError> {
    Request::get(url).send()
}

pub fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    if bytes < 1024 * 1024 {
        return format!("{:.1} KB", bytes as f64 / 1024.0);
    }
    let mut value = bytes as f64 / (1024.0 * 1024.0);
    let mut unit = "MB";
    for next in ["GB", "TB"] {
        if value < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.2} {unit}")
}

pub fn unix_ms_to_date(ms: i64) -> String {
    let days = ms / 1000 / 86400;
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

use std::io::Read;
