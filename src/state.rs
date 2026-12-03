use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const APP: &str = "apk-dl";

pub fn state_dir() -> PathBuf {
    if let Some(v) = std::env::var_os("APK_DL_HOME") {
        let s = v.to_string_lossy().trim().to_string();
        if !s.is_empty() {
            return PathBuf::from(s);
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
    base.map_or_else(|| PathBuf::from("."), |b| b.join(APP))
}

pub fn cache_dir() -> PathBuf {
    state_dir().join("cache")
}

pub fn ensure_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
    }
    Ok(())
}

pub fn cache_get(key: &str) -> Option<Vec<u8>> {
    fs::read(cache_dir().join(key)).ok()
}

pub fn cache_put(key: &str, body: &[u8]) -> io::Result<()> {
    let dir = cache_dir();
    ensure_dir(&dir)?;
    let tmp = dir.join(format!("{key}.tmp"));
    fs::write(&tmp, body)?;
    fs::rename(tmp, dir.join(key))
}

pub fn clear_cache() -> io::Result<usize> {
    let dir = cache_dir();
    if !dir.exists() {
        return Ok(0);
    }
    let mut removed = 0;
    for entry in fs::read_dir(&dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_file() && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}
