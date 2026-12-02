use crate::fsutil::{self, Verify};
use crate::http;
use crate::model::Asset;
use std::fs;
use std::io::{Read, Write};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Progress {
    Off,
    On,
}

pub struct Options {
    pub out_dir: PathBuf,
    pub dry_run: bool,
    pub progress: Progress,
    pub no_verify: bool,
}

pub fn download(asset: &Asset, opt: &Options) -> Result<PathBuf, String> {
    if asset.url.is_empty() {
        return Err("ダウンロード URL がありません".into());
    }
    let name = if asset.file_name.is_empty() {
        fsutil::safe_filename(asset.url.rsplit('/').next().unwrap_or("download.apk"))
    } else {
        asset.file_name.clone()
    };
    let target = opt.out_dir.join(&name);
    if opt.dry_run {
        return Ok(target);
    }

    if let Ok(st) = fs::metadata(&opt.out_dir) {
        if !st.is_dir() {
            return Err(format!(
                "保存先 {} はファイルです。ディレクトリを指定してください",
                opt.out_dir.display()
            ));
        }
    }
    fs::create_dir_all(&opt.out_dir)
        .map_err(|e| format!("保存先 {} を作成できません: {e}", opt.out_dir.display()))?;

    let part = target.with_extension("part");
    let resp = http::agent()
        .get(&asset.url)
        .set("Accept", "application/vnd.android.package-archive,*/*")
        .call()
        .map_err(|e| {
            let f = match e {
                ureq::Error::Status(code, _) if code == 403 || code == 429 => {
                    http::FetchError::Refused(format!(
                        "HTTP {code}: 取得元が送信を拒否しました。このホストへの追加送信は行いません"
                    ))
                }
                other => match other {
                    ureq::Error::Status(code, r) => {
                        http::FetchError::Status(code, r.into_string().unwrap_or_default())
                    }
                    ureq::Error::Transport(t) => http::FetchError::Network(t.to_string()),
                },
            };
            f.message()
        })?;

    let total = resp
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(asset.size);
    let mut f = fs::File::create(&part)
        .map_err(|e| format!("保存先 {} を作成できません: {e}", part.display()))?;
    let mut reader = resp.into_reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut written: u64 = 0;
    let mut last_report = std::time::Instant::now();
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("ダウンロード接続失敗: {e}"))?;
        if n == 0 {
            break;
        }
        f.write_all(&buf[..n])
            .map_err(|e| format!("保存先 {} に書けません: {e}", part.display()))?;
        written += n as u64;
        if opt.progress == Progress::On && last_report.elapsed().as_millis() >= 200 {
            report(written, total);
            last_report = std::time::Instant::now();
        }
    }
    f.flush().ok();
    drop(f);
    if opt.progress == Progress::On {
        report(written, total);
        eprintln!();
    }

    if !opt.no_verify {
        let algo = asset
            .digest_pair()
            .or_else(|| if asset.md5.is_empty() { None } else { Some(("md5", asset.md5.as_str())) });
        match fsutil::verify(&part, asset.size, algo) {
            Ok(Verify::Ok) => {}
            Ok(Verify::SizeMismatch { got, want }) => {
                let _ = fs::remove_file(&part);
                return Err(format!("サイズ不一致のため破棄しました: 取得 {got} / 期待 {want}"));
            }
            Ok(Verify::DigestMismatch { algo, got, want }) => {
                let _ = fs::remove_file(&part);
                return Err(format!("{algo} 不一致のため破棄しました: 取得 {got} / 期待 {want}"));
            }
            Err(e) => return Err(format!("検証できません: {e}")),
        }
    }

    fs::rename(&part, &target)
        .map_err(|e| format!("保存先 {} を確定できません: {e}", target.display()))?;
    Ok(fsutil::abs_path(&target))
}

fn report(written: u64, total: u64) {
    if total > 0 {
        eprint!(
            "\r  {:5.1}%  {}/{}",
            100.0 * written as f64 / total as f64,
            http::human_size(written),
            http::human_size(total)
        );
    } else {
        eprint!("\r  {}", http::human_size(written));
    }
}

impl Asset {
    fn digest_pair(&self) -> Option<(&'static str, &str)> {
        if !self.sha256.is_empty() {
            Some(("sha256", self.sha256.as_str()))
        } else {
            None
        }
    }
}
