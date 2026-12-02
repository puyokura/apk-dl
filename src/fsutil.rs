use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// 保存名に使えない文字を `_` に置換する。`/` を含む名前が実在したため必須。
pub fn safe_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        let bad = matches!(
            c,
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' | '\n' | '\r' | '\t'
        );
        out.push(if bad { '_' } else { c });
    }
    let trimmed = out.trim().trim_start_matches('.').to_string();
    if trimmed.is_empty() {
        "download.apk".to_string()
    } else {
        trimmed
    }
}

#[derive(Debug)]
pub enum Verify {
    Ok,
    SizeMismatch { got: u64, want: u64 },
    DigestMismatch { algo: &'static str, got: String, want: String },
}

pub fn digest_file(path: &Path, algo: &str) -> io::Result<String> {
    let mut f = fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    match algo {
        "sha256" => {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            Ok(hex(&h.finalize()))
        }
        _ => {
            use md5::{Digest, Md5};
            let mut h = Md5::new();
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            Ok(hex(&h.finalize()))
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// 取得したファイルを検証する。
pub fn verify(path: &Path, want_size: u64, algo: Option<(&str, &str)>) -> io::Result<Verify> {
    let got = fs::metadata(path)?.len();
    if want_size > 0 && got != want_size {
        return Ok(Verify::SizeMismatch { got, want: want_size });
    }
    if let Some((name, want)) = algo {
        if !want.is_empty() {
            let got = digest_file(path, name)?;
            let normalized = normalize_digest(want);
            if !got.eq_ignore_ascii_case(&normalized) {
                return Ok(Verify::DigestMismatch {
                    algo: if name == "md5" { "md5" } else { "sha256" },
                    got,
                    want: want.to_string(),
                });
            }
        }
    }
    Ok(Verify::Ok)
}

fn normalize_digest(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_hexdigit())
        .collect::<String>()
        .to_ascii_lowercase()
}

pub fn abs_path(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)
}
