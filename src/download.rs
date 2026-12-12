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
    let mut req = agent.get(url).header("User-Agent", "DroidNest/1.0.0");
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

/// Runtime package asset base name for this OS. Windows keeps the
/// historic `runtime.zip`; Linux/macOS packages must be named
/// `runtime-linux.zip` / `runtime-macos.zip` (split parts:
/// `runtime-linux.zip.part-00`, …) so a Windows runtime — whose
/// emulator/adb binaries cannot run elsewhere — is never offered
/// to the wrong OS.
pub fn runtime_asset_base() -> &'static str {
    match crate::platform::os_key() {
        "linux" => "runtime-linux.zip",
        "macos" => "runtime-macos.zip",
        _ => "runtime.zip",
    }
}

/// Ask GitHub for the latest release and pick the runtime assets
/// for this OS: a single zip if published, otherwise split parts
/// in order. Sizes and SHA-256 digests come from the API, so
/// verification uses exact expected values, never guesses.
pub fn fetch_runtime_parts() -> Result<Vec<RuntimePart>, String> {
    let mut resp = agent()
        .get(RELEASE_API)
        .header("User-Agent", "DroidNest/1.0.0")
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
        let base = runtime_asset_base();
        let is_runtime = name == base
            || name.starts_with(&format!("{base}.part-"));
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
    if let Some(single) = parts.iter().find(|p| p.name == runtime_asset_base()) {
        return Ok(vec![single.clone()]);
    }
    parts.sort_by(|a, b| a.name.cmp(&b.name));
    if parts.is_empty() {
        return Err(log_strings().err_no_asset);
    }
    Ok(parts)
}

// ---- Google official runtime components (Linux / macOS) ----
//
// The published runtime.zip contains Windows binaries and cannot
// run elsewhere. Until per-OS runtime packages are published on
// GitHub Releases, Linux/macOS builds download the three official
// components from Google (dl.google.com) and assemble the same
// runtime/ layout: emulator + platform-tools + Android 14
// google_apis_playstore system image for the host ABI. Sizes come
// from Google's repository XML and are verified exactly; the
// components remain under the Android SDK license terms.

#[cfg_attr(windows, allow(dead_code))]
pub struct GoogleComponent {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[cfg_attr(windows, allow(dead_code))]
fn fetch_text(url: &str) -> Result<String, String> {
    let mut resp = agent()
        .get(url)
        .header("User-Agent", "DroidNest/1.0.0")
        .call()
        .map_err(|e| log_fill(&log_strings().err_release, "error", &e.to_string()))?;
    resp.body_mut()
        .read_to_string()
        .map_err(|e| log_fill(&log_strings().err_release, "error", &e.to_string()))
}

/// Pick the stable archive for `package` matching host-os/arch
/// from Android repository XML. Preview entries carry no
/// <revision> and are skipped; highest revision wins.
/// Returns (filename, exact size).
#[cfg_attr(windows, allow(dead_code))]
pub fn parse_google_archive(
    xml: &str,
    package: &str,
    host_os: &str,
    host_arch: Option<&str>,
) -> Option<(String, u64)> {
    let mut best: Option<((u64, u64, u64), String, u64)> = None;
    for chunk in xml.split("<remotePackage ").skip(1) {
        let Some(path_end) = chunk.find('"') else { continue };
        // chunk starts after `<remotePackage `, first attr is path="…"
        let head = &chunk[..chunk.find('>').unwrap_or(chunk.len())];
        if !head.contains(&format!("path=\"{package}\"")) {
            continue;
        }
        let _ = path_end;
        let body = chunk.split("</remotePackage>").next().unwrap_or(chunk);
        // Stable channel only: dev/beta entries (channel-1/2)
        // can carry HIGHER revisions than stable — first-match
        // or max-revision alone would ship a dev emulator.
        if body.contains("channelRef") && !body.contains("channelRef ref=\"channel-0\"") {
            continue;
        }
        // Stable only: must carry a revision.
        let Some(rev) = tag_text(body, "revision") else {
            continue;
        };
        let num = |tag: &str| {
            tag_text(&rev, tag)
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        let revision = (num("major"), num("minor"), num("micro"));
        for archive in body.split("<archive>").skip(1) {
            let archive = archive.split("</archive>").next().unwrap_or(archive);
            let os = tag_text(archive, "host-os");
            if let Some(os) = &os {
                if os.trim() != host_os {
                    continue;
                }
            }
            if let (Some(want), Some(got)) = (host_arch, tag_text(archive, "host-arch")) {
                if got.trim() != want {
                    continue;
                }
            }
            let (Some(url), Some(size)) = (
                tag_text(archive, "url"),
                tag_text(archive, "size").and_then(|s| s.trim().parse::<u64>().ok()),
            ) else {
                continue;
            };
            let url = url.trim().to_string();
            if url.is_empty() || size == 0 {
                continue;
            }
            if best.as_ref().map(|(r, _, _)| revision > *r).unwrap_or(true) {
                best = Some((revision, url, size));
            }
        }
    }
    best.map(|(_, url, size)| (url, size))
}

#[cfg_attr(windows, allow(dead_code))]
fn tag_text(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].to_string())
}

/// Resolve the three Google components for this host.
/// Order: emulator, platform-tools, system image.
#[cfg_attr(windows, allow(dead_code))]
pub fn fetch_google_components() -> Result<Vec<GoogleComponent>, String> {
    let (host_os, host_arch) = match crate::platform::os_key() {
        "linux" => ("linux", Some("x64")),
        "macos" => (
            "macosx",
            Some(if cfg!(target_arch = "aarch64") {
                "aarch64"
            } else {
                "x64"
            }),
        ),
        _ => return Err(log_strings().err_no_asset),
    };
    let repo = fetch_text("https://dl.google.com/android/repository/repository2-3.xml")?;
    let mut out = Vec::new();
    for package in ["emulator", "platform-tools"] {
        // platform-tools archives carry no host-arch.
        let arch = if package == "emulator" { host_arch } else { None };
        let (file, size) = parse_google_archive(&repo, package, host_os, arch)
            .ok_or_else(|| log_strings().err_no_asset)?;
        out.push(GoogleComponent {
            name: file.clone(),
            url: format!("https://dl.google.com/android/repository/{file}"),
            size,
        });
    }
    let abi = crate::platform::host_abi();
    let sys_xml = fetch_text(
        "https://dl.google.com/android/repository/sys-img/google_apis_playstore/sys-img2-3.xml",
    )?;
    let package = format!("system-images;android-34;google_apis_playstore;{abi}");
    let (file, size) = parse_google_archive(&sys_xml, &package, host_os, None)
        .ok_or_else(|| log_strings().err_no_asset)?;
    out.push(GoogleComponent {
        name: file.clone(),
        url: format!(
            "https://dl.google.com/android/repository/sys-img/google_apis_playstore/{file}"
        ),
        size,
    });
    Ok(out)
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_split_parts_with_digests() {
        let base = runtime_asset_base();
        let json = format!(
            r#"{{"assets":[
            {{"name":"WinDroid-Setup.exe","size":10,"browser_download_url":"https://x/s","digest":"sha256:aa"}},
            {{"name":"runtime-otheros.zip.part-00","size":999,"browser_download_url":"https://x/win","digest":"sha256:ww"}},
            {{"name":"{base}.part-01","size":200,"browser_download_url":"https://x/1","digest":"sha256:bb"}},
            {{"name":"{base}.part-00","size":300,"browser_download_url":"https://x/0","digest":"sha256:cc"}}
        ]}}"#
        );
        let parts = parse_runtime_parts(&json).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].name, format!("{base}.part-00"));
        assert_eq!(parts[0].size, 300);
        assert_eq!(parts[0].sha256.as_deref(), Some("cc"));
    }

    #[test]
    fn parse_single_zip_preferred() {
        let base = runtime_asset_base();
        let json = format!(
            r#"{{"assets":[
            {{"name":"{base}.part-00","size":300,"browser_download_url":"https://x/0"}},
            {{"name":"{base}","size":500,"browser_download_url":"https://x/z"}}
        ]}}"#
        );
        let parts = parse_runtime_parts(&json).unwrap();
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].name, base);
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

    #[test]
    fn google_xml_picks_stable_host_archive() {
        // Trimmed shape of dl.google.com repository2-3.xml: a
        // preview entry (no revision) and a stable entry; only
        // the stable archive for our host-os/arch may be picked.
        let xml = r#"
        <remotePackage path="emulator">
          <channelRef ref="channel-2"/>
          <revision><major>99</major><minor>0</minor><micro>0</micro></revision>
          <archives><archive><complete><size>1</size>
          <url>emulator_linux_x64-999.zip</url></complete>
          <host-os>linux</host-os><host-arch>x64</host-arch></archive></archives>
        </remotePackage>
        <remotePackage path="emulator">
          <channelRef ref="channel-0"/>
          <revision><major>37</major><minor>4</minor><micro>3</micro></revision>
          <archives>
          <archive><complete><size>353571953</size>
          <url>emulator-linux_x64-17110731.zip</url></complete>
          <host-os>linux</host-os><host-arch>x64</host-arch></archive>
          <archive><complete><size>417393611</size>
          <url>emulator-darwin_aarch64-17110731.zip</url></complete>
          <host-os>macosx</host-os><host-arch>aarch64</host-arch></archive>
          </archives>
        </remotePackage>"#;
        let linux = parse_google_archive(xml, "emulator", "linux", Some("x64")).unwrap();
        assert_eq!(linux.0, "emulator-linux_x64-17110731.zip");
        assert_eq!(linux.1, 353571953);
        let mac = parse_google_archive(xml, "emulator", "macosx", Some("aarch64")).unwrap();
        assert_eq!(mac.0, "emulator-darwin_aarch64-17110731.zip");
        assert!(parse_google_archive(xml, "emulator", "windows", Some("x64")).is_none());
    }
}
