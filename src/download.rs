use crate::fsutil::{self, VerifyError};
use crate::http;
use crate::model::Asset;
use std::fs;
use std::io::Write;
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
    let response = http::get(&asset.url).map_err(|e| e.message())?;
    if response.status != 200 {
        return Err(format!(
            "ダウンロードに失敗しました: HTTP {}",
            response.status
        ));
    }

    let mut file = fs::File::create(&part).map_err(|e| format!("保存先を作成できません: {e}"))?;
    file.write_all(&response.body)
        .map_err(|e| format!("保存先に書き込めません: {e}"))?;
    file.flush().ok();
    drop(file);

    if options.verify {
        match fsutil::verify(&part, asset.size, &asset.sha256) {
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
                    "SHA-256 が一致しないため破棄しました: 取得 {got} / 期待 {want}"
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

pub fn url_asset(url: &str) -> Asset {
    let name = url
        .split('?')
        .next()
        .unwrap_or(url)
        .rsplit('/')
        .next()
        .unwrap_or("download.apk");
    Asset {
        url: url.to_string(),
        file_name: fsutil::safe_filename(name),
        size: 0,
        sha256: String::new(),
    }
}
