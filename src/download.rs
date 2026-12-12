//! Native HTTP download (ureq + Windows SChannel via native-tls).
//!
//! No child process is spawned, so nothing can flash on screen.
//! Downloads are resumable (Range request against the `.part`
//! file), size-checked against the server's declared length, and
//! SHA-256 verified when the expected digest is known (GitHub
//! Release assets publish one). A partial or corrupt file is
//! never renamed into place — the old "incomplete package" bugs
//! (declared-complete-but-wasn't, guessed minimum sizes) must not
//! come back.

use crate::i18n::{log_fill, log_strings};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub(crate) fn agent() -> ureq::Agent {
    // ureq defaults to the Rustls provider; we compiled native-tls
    // (Windows SChannel), so select it explicitly.
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::NativeTls)
                .build(),
        )
        .build()
        .new_agent()
}

/// Progress snapshot for the UI: bytes done, total if known,
/// current speed in bytes/sec (smoothed).
#[derive(Clone, Copy, Default)]
pub struct Progress {
    pub done: u64,
    pub total: Option<u64>,
    pub speed: u64,
}

impl Progress {
    pub fn pct(&self) -> u8 {
        match self.total {
            Some(t) if t > 0 => ((self.done.saturating_mul(100)) / t).min(100) as u8,
            _ => 0,
        }
    }
}

/// Download `url` to `dest`, resuming from an existing `.part`
/// file when the server honours Range. `expected_size` /
/// `expected_sha256` come from the release metadata when known;
/// the finished file must match both exactly or it is rejected
/// (and the `.part` kept for resume only when it is a strict
/// prefix — a size/hash mismatch on a complete-length file means
/// corruption, so it is deleted rather than resumed forever).
pub fn download_resumable(
    url: &str,
    dest: &Path,
    expected_size: Option<u64>,
    expected_sha256: Option<&str>,
    progress: &dyn Fn(Progress),
) -> Result<PathBuf, String> {
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| log_fill(&log_fill(&log_strings().err_create, "what", "download"), "error", &e.to_string()))?;
    }
    // Append, don't replace the extension: runtime.zip.part-00 and
    // part-01 must not share one .part file.
    let part = PathBuf::from(format!("{}.part", dest.display()));
    let mut have = part.metadata().map(|m| m.len()).unwrap_or(0);
    if let Some(size) = expected_size {
        if have > size {
            // Longer than the real file: corrupt, start over.
            let _ = std::fs::remove_file(&part);
            have = 0;
        }
    }

    let agent = agent();
    let mut req = agent.get(url).header("User-Agent", "WinDroid/1.0.0");
    if have > 0 {
        req = req.header("Range", &format!("bytes={have}-"));
    }
    let mut resp = req.call().map_err(|e| log_fill(&log_fill(&log_strings().err_failed, "what", "download"), "error", &e.to_string()))?;
    let status = resp.status().as_u16();
    let resumed = status == 206 && have > 0;
    if status != 200 && !resumed {
        return Err(log_fill(&log_strings().err_http, "status", &status.to_string()));
    }
    if !resumed {
        have = 0; // server ignored Range; full body follows
    }
    let body_len = resp.body().content_length();
    let total = expected_size.or_else(|| body_len.map(|b| b + have));

    let mut file = if resumed {
        std::fs::OpenOptions::new()
            .append(true)
            .open(&part)
            .map_err(|e| log_fill(&log_fill(&log_strings().err_open, "what", &part.display().to_string()), "error", &e.to_string()))?
    } else {
        std::fs::File::create(&part)
            .map_err(|e| log_fill(&log_fill(&log_strings().err_create, "what", &part.display().to_string()), "error", &e.to_string()))?
    };
    let mut reader = resp.body_mut().as_reader();
    let mut buf = vec![0u8; 256 * 1024];
    let mut done = have;
    let start = std::time::Instant::now();
    let mut last_report = std::time::Instant::now();
    let mut last_done = done;
    let mut speed: u64 = 0;
    progress(Progress { done, total, speed: 0 });
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| log_fill(&log_strings().err_download_interrupted, "error", &e.to_string()))?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])
            .map_err(|e| log_fill(&log_fill(&log_strings().err_write, "what", &part.display().to_string()), "error", &e.to_string()))?;
        done += n as u64;
        if last_report.elapsed() >= std::time::Duration::from_millis(250) {
            let dt = last_report.elapsed().as_secs_f64();
            let inst = ((done - last_done) as f64 / dt) as u64;
            speed = if speed == 0 { inst } else { (speed * 3 + inst) / 4 };
            last_report = std::time::Instant::now();
            last_done = done;
            progress(Progress { done, total, speed });
        }
    }
    file.flush().ok();
    drop(file);
    let _ = start;

    // Completeness: exact size when known, never a guessed minimum.
    if let Some(size) = total {
        if done < size {
            return Err(log_fill(
                &log_fill(&log_strings().err_incomplete, "done", &done.to_string()),
                "size",
                &size.to_string(),
            ));
        }
        if done > size {
            let _ = std::fs::remove_file(&part);
            return Err(log_strings().err_size_mismatch);
        }
    }
    if done == 0 {
        let _ = std::fs::remove_file(&part);
        return Err(log_strings().err_empty);
    }
    if let Some(want) = expected_sha256 {
        let got = sha256_file(&part)?;
        if !got.eq_ignore_ascii_case(want) {
            let _ = std::fs::remove_file(&part);
            return Err(log_strings().err_checksum);
        }
    }
    let _ = std::fs::remove_file(dest);
    std::fs::rename(&part, dest).map_err(|e| log_fill(&log_fill(&log_strings().err_write, "what", &dest.display().to_string()), "error", &e.to_string()))?;
    progress(Progress { done, total, speed });
    Ok(dest.to_path_buf())
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file =
        std::fs::File::open(path).map_err(|e| log_fill(&log_fill(&log_strings().err_open, "what", &path.display().to_string()), "error", &e.to_string()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| log_fill(&log_fill(&log_strings().err_read, "what", &path.display().to_string()), "error", &e.to_string()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Simple one-shot download (Lawnchair APK): percent callback,
/// resumable underneath.
pub fn download_to(
    url: &str,
    dest: &Path,
    progress: &dyn Fn(u8),
) -> Result<PathBuf, String> {
    download_resumable(url, dest, None, None, &|p| progress(p.pct()))
}

/// One downloadable piece of the runtime package.
#[derive(Clone, Debug)]
pub struct RuntimePart {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

pub const RELEASE_API: &str =
    "https://api.github.com/repos/sayyidlan/WinDroid/releases/latest";

/// Ask GitHub for the latest release and pick the runtime assets:
/// a single `runtime.zip` if published, otherwise the split
/// `runtime.zip.part-00`, `part-01`, … in order. Sizes and
/// SHA-256 digests come from the API, so verification uses exact
/// expected values, never guesses.
pub fn fetch_runtime_parts() -> Result<Vec<RuntimePart>, String> {
    let mut resp = agent()
        .get(RELEASE_API)
        .header("User-Agent", "WinDroid/1.0.0")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| log_fill(&log_strings().err_release, "error", &e.to_string()))?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| log_fill(&log_strings().err_release, "error", &e.to_string()))?;
    parse_runtime_parts(&body)
}

pub fn parse_runtime_parts(json: &str) -> Result<Vec<RuntimePart>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| log_fill(&log_strings().err_release, "error", &e.to_string()))?;
    let assets = v
        .get("assets")
        .and_then(|a| a.as_array())
        .ok_or_else(|| log_fill(&log_strings().err_release, "error", "no assets"))?;
    let mut parts: Vec<RuntimePart> = Vec::new();
    for a in assets {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        let is_runtime = name == "runtime.zip"
            || name.starts_with("runtime.zip.part-");
        if !is_runtime {
            continue;
        }
        let url = a
            .get("browser_download_url")
            .and_then(|u| u.as_str())
            .unwrap_or("")
            .to_string();
        let size = a.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
        let sha256 = a
            .get("digest")
            .and_then(|d| d.as_str())
            .and_then(|d| d.strip_prefix("sha256:"))
            .map(|s| s.to_string());
        if !url.is_empty() && size > 0 {
            parts.push(RuntimePart {
                name: name.to_string(),
                url,
                size,
                sha256,
            });
        }
    }
    // Single zip wins; otherwise split parts in name order.
    if let Some(single) = parts.iter().find(|p| p.name == "runtime.zip") {
        return Ok(vec![single.clone()]);
    }
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    if parts.is_empty() {
        return Err(log_strings().err_no_asset);
    }
    Ok(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_split_parts_with_digests() {
        let json = r#"{"assets":[
            {"name":"WinDroid-Setup.exe","size":10,"browser_download_url":"https://x/s","digest":"sha256:aa"},
            {"name":"runtime.zip.part-01","size":200,"browser_download_url":"https://x/1","digest":"sha256:bb"},
            {"name":"runtime.zip.part-00","size":300,"browser_download_url":"https://x/0","digest":"sha256:cc"}
        ]}"#;
        let parts = parse_runtime_parts(json).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, "runtime.zip.part-00");
        assert_eq!(parts[0].size, 300);
        assert_eq!(parts[0].sha256.as_deref(), Some("cc"));
    }

    #[test]
    fn parse_single_zip_preferred() {
        let json = r#"{"assets":[
            {"name":"runtime.zip.part-00","size":300,"browser_download_url":"https://x/0"},
            {"name":"runtime.zip","size":500,"browser_download_url":"https://x/z"}
        ]}"#;
        let parts = parse_runtime_parts(json).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, "runtime.zip");
    }

    #[test]
    fn sha256_known_vector() {
        let dir = std::env::temp_dir().join("windroid-sha-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("abc.bin");
        std::fs::write(&p, b"abc").unwrap();
        assert_eq!(
            sha256_file(&p).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
