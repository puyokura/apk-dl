use std::io::Read;
use std::time::Duration;

pub const USER_AGENT: &str = concat!("apk-dl/", env!("CARGO_PKG_VERSION"));

#[derive(Debug)]
pub enum HttpError {
    /// 403・429。当該ホストへの追加送信は行わない。
    Refused(u16, String),
    Status(u16, String),
    Transport(String),
}

impl HttpError {
    pub fn message(&self) -> String {
        match self {
            HttpError::Refused(code, url) => {
                format!("HTTP {code}: 送信を拒否されました。以後このホストへ送信しません ({url})")
            }
            HttpError::Status(code, url) => format!("HTTP {code}: {url}"),
            HttpError::Transport(m) => format!("接続に失敗しました: {m}"),
        }
    }
}

/// 上書きできる待ち時間。`APK_DL_TIMEOUT` は秒。
fn timeout_secs() -> u64 {
    std::env::var("APK_DL_TIMEOUT")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(60)
}

/// `APK_DL_PROXY` を優先し、無ければ標準の `HTTPS_PROXY` 系を読む。
fn proxy_setting() -> Option<String> {
    for key in [
        "APK_DL_PROXY",
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
    ] {
        if let Ok(value) = std::env::var(key) {
            let trimmed = value.trim().to_string();
            if !trimmed.is_empty() {
                return Some(trimmed);
            }
        }
    }
    None
}

/// プロキシ URL として使える形か。ureq は不正な文字列もホストとして
/// 受け取ってしまうため、ここで弾いて直接接続へ落とす。
fn proxy_url_is_valid(raw: &str) -> bool {
    let (scheme, rest) = match raw.split_once("://") {
        Some(pair) => pair,
        None => return false,
    };
    if !matches!(
        scheme.to_ascii_lowercase().as_str(),
        "http" | "https" | "socks4" | "socks4a" | "socks5"
    ) {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match host_port.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (host_port, None),
    };
    if host.is_empty() {
        return false;
    }
    if !host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '[' | ']'))
    {
        return false;
    }
    if let Some(port) = port {
        if port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()) {
            return false;
        }
    }
    true
}

pub fn agent() -> ureq::Agent {
    let timeout = timeout_secs();
    let builder = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(timeout.min(10)))
        .timeout(Duration::from_secs(timeout))
        .user_agent(USER_AGENT);
    match proxy_setting() {
        Some(raw) => match ureq::Proxy::new(&raw) {
            Ok(proxy) if proxy_url_is_valid(&raw) => builder.proxy(proxy),
            // 値はあるが使えない。環境変数の自動読み取りも止めて直接接続にする。
            _ => builder.try_proxy_from_env(false),
        },
        None => builder,
    }
    .build()
}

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

    pub fn header(mut self, key: &str, value: &str) -> Self {
        self.headers.push((key.to_string(), value.to_string()));
        self
    }

    pub fn send(&self) -> Result<Response, HttpError> {
        let agent = agent();
        let mut req = agent.get(&self.url);
        for (key, value) in &self.headers {
            req = req.set(key, value);
        }
        let resp = req.call().map_err(|e| classify(e, &self.url))?;
        let status = resp.status();
        let mut buf = Vec::new();
        resp.into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| HttpError::Transport(e.to_string()))?;
        Ok(Response { status, body: buf })
    }

    /// 4xx も含めて応答を返す。拒否の判定は呼び出し側が行う。
    pub fn send_allow_error(&self) -> Result<Response, HttpError> {
        let agent = agent();
        let mut req = agent.get(&self.url);
        for (key, value) in &self.headers {
            req = req.set(key, value);
        }
        match req.call() {
            Ok(resp) => {
                let status = resp.status();
                let mut buf = Vec::new();
                resp.into_reader()
                    .read_to_end(&mut buf)
                    .map_err(|e| HttpError::Transport(e.to_string()))?;
                Ok(Response { status, body: buf })
            }
            Err(ureq::Error::Status(code, resp)) => {
                let mut buf = Vec::new();
                let _ = resp.into_reader().read_to_end(&mut buf);
                Ok(Response {
                    status: code,
                    body: buf,
                })
            }
            Err(ureq::Error::Transport(t)) => Err(HttpError::Transport(t.to_string())),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

fn classify(e: ureq::Error, url: &str) -> HttpError {
    match e {
        ureq::Error::Status(code, _) => {
            if code == 403 || code == 429 {
                return HttpError::Refused(code, url.to_string());
            }
            HttpError::Status(code, url.to_string())
        }
        ureq::Error::Transport(t) => HttpError::Transport(t.to_string()),
    }
}

pub fn get(url: &str) -> Result<Response, HttpError> {
    Request::get(url).send()
}

/// 応答を保存先へ流し込む。全体をメモリに載せない。
pub fn fetch_to_file(
    url: &str,
    headers: &[(String, String)],
    target: &std::path::Path,
    resume: bool,
) -> Result<(u16, u64), HttpError> {
    let offset = if resume {
        std::fs::metadata(target).map(|m| m.len()).unwrap_or(0)
    } else {
        0
    };
    let agent = agent();
    let mut req = agent.get(url);
    for (key, value) in headers {
        req = req.set(key, value);
    }
    if offset > 0 {
        req = req.set("Range", &format!("bytes={offset}-"));
    }
    let resp = match req.call() {
        Ok(response) => response,
        Err(ureq::Error::Status(_code, response)) => response,
        Err(ureq::Error::Transport(t)) => return Err(HttpError::Transport(t.to_string())),
    };
    let status = resp.status();
    let mut reader = resp.into_reader();
    let mut file = if status == 206 && offset > 0 {
        std::fs::OpenOptions::new()
            .append(true)
            .open(target)
            .map_err(|e| HttpError::Transport(e.to_string()))?
    } else {
        std::fs::File::create(target).map_err(|e| HttpError::Transport(e.to_string()))?
    };
    let copied =
        std::io::copy(&mut reader, &mut file).map_err(|e| HttpError::Transport(e.to_string()))?;
    Ok((status, copied))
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
