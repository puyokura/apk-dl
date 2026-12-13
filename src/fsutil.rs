use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub fn safe_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        let bad = matches!(
            c,
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' | '\n' | '\r' | '\t'
        );
        out.push(if bad { '_' } else { c });
    }
    let cleaned = out.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() {
        "download.apk".to_string()
    } else {
        cleaned
    }
}

#[derive(Debug)]
pub enum VerifyError {
    Size { got: u64, want: u64 },
    Digest { got: String, want: String },
    Io(String),
}

pub fn digest_file(path: &Path, algo: &str) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 16];
    match algo {
        "sha256" => {
            use sha2::{Digest, Sha256};
            let mut hasher = Sha256::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex(&hasher.finalize()))
        }
        "sha1" => {
            use sha1::{Digest, Sha1};
            let mut hasher = Sha1::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex(&hasher.finalize()))
        }
        _ => {
            use md5::{Digest, Md5};
            let mut hasher = Md5::new();
            loop {
                let n = file.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            Ok(hex(&hasher.finalize()))
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

/// サイズとダイジェストを照合する。`digest` は (アルゴリズム名, 期待値)。
pub fn verify(
    path: &Path,
    want_size: u64,
    digest: Option<(&str, &str)>,
) -> Result<(), VerifyError> {
    let got_size = fs::metadata(path)
        .map_err(|e| VerifyError::Io(e.to_string()))?
        .len();
    if want_size > 0 && got_size != want_size {
        return Err(VerifyError::Size {
            got: got_size,
            want: want_size,
        });
    }
    if let Some((algo, want)) = digest {
        if !want.is_empty() {
            let got = digest_file(path, algo).map_err(|e| VerifyError::Io(e.to_string()))?;
            if !got.eq_ignore_ascii_case(want) {
                return Err(VerifyError::Digest {
                    got,
                    want: want.to_string(),
                });
            }
        }
    }
    Ok(())
}

pub fn absolute(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}
