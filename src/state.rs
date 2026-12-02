use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const APP: &str = "apk-dl";

/// 状態ディレクトリ。`APK_DL_HOME` → OS 既定。
pub fn state_dir() -> PathBuf {
    if let Ok(v) = std::env::var("APK_DL_HOME") {
        if !v.trim().is_empty() {
            return PathBuf::from(v);
        }
    }
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    };
    base.unwrap_or_else(|| PathBuf::from(".")).join(APP)
}

pub fn cache_dir() -> PathBuf {
    state_dir().join("cache")
}

pub fn ensure_dir(p: &Path) -> io::Result<()> {
    fs::create_dir_all(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(p, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

/// キャッシュ付きの GET。TTL 内なら保存済みを読む。
pub fn cached_fetch<F>(url: &str, ttl_secs: u64, force: bool, fetch: F) -> Result<Vec<u8>, String>
where
    F: FnOnce(&str) -> Result<Vec<u8>, String>,
{
    let key = crate::http::url_key(url);
    let dir = cache_dir();
    let body = dir.join(format!("{key}.body"));
    let stamp = dir.join(format!("{key}.stamp"));

    if !force {
        if let (Ok(meta), Ok(raw)) = (fs::metadata(&stamp), fs::read(&body)) {
            if let Ok(modified) = meta.modified() {
                if let Ok(age) = modified.elapsed() {
                    if age.as_secs() < ttl_secs {
                        return Ok(raw);
                    }
                }
            }
        }
    }

    let fresh = fetch(url)?;
    if ensure_dir(&dir).is_ok() {
        let tmp = dir.join(format!("{key}.tmp"));
        if fs::write(&tmp, &fresh).is_ok() {
            let _ = fs::rename(&tmp, &body);
            let _ = fs::write(&stamp, b"");
        }
    }
    Ok(fresh)
}

pub fn clear_cache() -> io::Result<usize> {
    let dir = cache_dir();
    let mut n = 0;
    if dir.exists() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            if fs::remove_file(entry.path()).is_ok() {
                n += 1;
            }
        }
    }
    Ok(n)
}
