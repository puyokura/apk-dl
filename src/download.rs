use crate::fsutil::{self, VerifyError};
use crate::http;
use crate::model::Asset;
use std::fs;
use std::path::PathBuf;

pub struct Options {
    pub out_dir: PathBuf,
    pub dry_run: bool,
    pub verify: bool,
}

pub fn download(asset: &Asset, options: &Options) -> Result<PathBuf, String> {
    if asset.url.is_empty() {
        return Err("ダウンロード URL を特定できません".to_string());
    }
    let target = options.out_dir.join(&asset.file_name);
    if options.dry_run {
        return Ok(target);
    }

    if let Ok(meta) = fs::metadata(&options.out_dir) {
        if !meta.is_dir() {
            return Err(format!(
                "保存先 {} はディレクトリではありません",
                options.out_dir.display()
            ));
        }
    }
    fs::create_dir_all(&options.out_dir).map_err(|e| format!("保存先を作成できません: {e}"))?;

    let part = target.with_extension("part");
    let sources: Vec<&String> = std::iter::once(&asset.url)
        .chain(asset.alt_urls.iter())
        .collect();
    let mut last_error = String::new();
    let mut fetched = false;
    for source in &sources {
        match write_response(source, &part) {
            Ok(()) => {
                fetched = true;
                break;
            }
            Err(message) => last_error = message,
        }
    }
    if !fetched {
        return Err(format!("ダウンロードに失敗しました: {last_error}"));
    }

    if options.verify {
        let digest = if !asset.sha1.is_empty() {
            Some(("sha1", asset.sha1.as_str()))
        } else if !asset.sha256.is_empty() {
            Some(("sha256", asset.sha256.as_str()))
        } else if !asset.md5.is_empty() {
            Some(("md5", asset.md5.as_str()))
        } else {
            None
        };
        match fsutil::verify(&part, asset.size, digest) {
            Ok(()) => {}
            Err(VerifyError::Size { got, want }) => {
                let _ = fs::remove_file(&part);
                return Err(format!(
                    "サイズが一致しないため破棄しました: 取得 {got} / 期待 {want}"
                ));
            }
            Err(VerifyError::Digest { got, want }) => {
                let _ = fs::remove_file(&part);
                return Err(format!(
                    "ダイジェストが一致しないため破棄しました: 取得 {got} / 期待 {want}"
                ));
            }
            Err(VerifyError::Io(e)) => {
                let _ = fs::remove_file(&part);
                return Err(format!("検証できません: {e}"));
            }
        }
    }

    fs::rename(&part, &target).map_err(|e| format!("保存先を確定できません: {e}"))?;
    Ok(fsutil::absolute(&target))
}

/// 1 つの取得元から保存先へ書く。転送の失敗は最大 2 回まで再試行し、
/// 途中まで書けていれば Range で続きから取り直す。
fn write_response(url: &str, part: &PathBuf) -> Result<(), String> {
    let mut last_error = String::new();
    for attempt in 0..3 {
        let resume = attempt > 0;
        match http::fetch_to_file(url, &[], part, resume) {
            Ok((200, _)) | Ok((206, _)) => return Ok(()),
            Ok((status, _)) => {
                let _ = fs::remove_file(part);
                return Err(format!("HTTP {status}"));
            }
            Err(error) => {
                last_error = error.message();
                if attempt == 2 {
                    break;
                }
            }
        }
    }
    let _ = fs::remove_file(part);
    Err(last_error)
}
