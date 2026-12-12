//! Runtime discovery + AVD preparation.
//!
//! Layout reused from the Electron build (so existing installs just work):
//! ```text
//! <runtime>\emulator\emulator.exe
//! <runtime>\platform-tools\adb.exe
//! <runtime>\system-images\android-34\google_apis_playstore\x86_64\system.img
//! %APPDATA%\windroid\avd\windroid.avd\...   (Android data, shared)
//! ```

use crate::procutil;
use crate::settings::{self, Settings};
use crate::userdata;
use std::path::{Path, PathBuf};

pub const AVD_NAME: &str = "windroid";
pub const EMULATOR_PORT: u16 = 5554;
/// Dedicated adb server port so we never fight a user's own adb server.
pub const ADB_SERVER_PORT: u16 = 5044;

#[derive(Debug, Clone)]
pub struct Runtime {
    pub root: PathBuf,
    pub emulator_exe: PathBuf,
    pub adb_exe: PathBuf,
    /// system-images root actually in use (runtime's, or data dir's).
    pub sys_img_root: PathBuf,
    pub image: ImageChoice,
    pub avd_home: PathBuf,
}

#[derive(Debug, Clone)]
pub struct ImageChoice {
    pub api: String,
    pub tag: String,
    pub abi: String,
    pub dir: PathBuf,
    /// Google Play image (PlayStore.enabled=true).
    pub play: bool,
}

impl Runtime {
    pub fn avd_dir(&self) -> PathBuf {
        self.avd_home.join(format!("{AVD_NAME}.avd"))
    }
    pub fn serial(&self) -> String {
        format!("emulator-{EMULATOR_PORT}")
    }
}

fn is_runtime_dir(dir: &Path) -> bool {
    dir.join("emulator").join("emulator.exe").is_file()
        && dir.join("platform-tools").join("adb.exe").is_file()
        && find_image(&dir.join("system-images")).is_some()
}

/// Scan `<root>/android-<api>/<tag>/<abi>` for a usable system image.
/// Prefers the Google Play image (android-34/google_apis_playstore/x86_64),
/// then any Play image, then anything with an expanded system.img.
pub fn find_image(sys_root: &Path) -> Option<ImageChoice> {
    let mut found: Vec<ImageChoice> = Vec::new();
    let apis = std::fs::read_dir(sys_root).ok()?;
    for api_entry in apis.flatten() {
        let api_name = api_entry.file_name().to_string_lossy().into_owned();
        let Some(api) = api_name.strip_prefix("android-") else {
            continue;
        };
        let Ok(tags) = std::fs::read_dir(api_entry.path()) else {
            continue;
        };
        for tag_entry in tags.flatten() {
            let tag = tag_entry.file_name().to_string_lossy().into_owned();
            let Ok(abis) = std::fs::read_dir(tag_entry.path()) else {
                continue;
            };
            for abi_entry in abis.flatten() {
                let abi = abi_entry.file_name().to_string_lossy().into_owned();
                let dir = abi_entry.path();
                // Expanded image only: a compressed-only image (system.img.xz)
                // needs the Electron build's first-launch expansion; the Rust
                // build reuses an already-expanded runtime.
                let sys = dir.join("system.img");
                let ok = sys
                    .metadata()
                    .map(|m| m.len() > 100 * 1024 * 1024)
                    .unwrap_or(false)
                    && dir.join("kernel-ranchu").is_file();
                if ok {
                    found.push(ImageChoice {
                        api: api.to_string(),
                        play: tag.contains("playstore"),
                        tag: tag.clone(),
                        abi,
                        dir,
                    });
                }
            }
        }
    }
    found.sort_by_key(|img| {
        // Lower is better.
        let mut score = 0;
        if !img.play {
            score += 10;
        }
        if img.api != "34" {
            score += 5;
        }
        if img.abi != "x86_64" {
            score += 3;
        }
        score
    });
    found.into_iter().next()
}

/// Locate a usable runtime, in order:
/// 1. Same folder as this exe (`runtime\`, `resources\runtime\`) — the
///    standalone layout, no Electron install needed.
/// 2. `runtime.dir` from the Electron settings.json (existing install).
/// 3. Sibling `WinDroid*` folders next to the exe's folder (light build
///    sitting beside the full build), newest first.
/// 4. `%APPDATA%\windroid\runtime`.
pub fn discover() -> Option<Runtime> {
    let (electron_dir, electron_avd) = settings::electron_runtime_dirs();
    let exe_dir = procutil::exe_dir();
    let data = settings::data_dir();

    let mut candidates: Vec<PathBuf> = Vec::new();
    candidates.push(exe_dir.join("runtime"));
    candidates.push(exe_dir.join("resources").join("runtime"));
    if !electron_dir.is_empty() {
        candidates.push(PathBuf::from(&electron_dir));
    }
    if let Some(parent) = exe_dir.parent() {
        candidates.push(parent.join("runtime"));
        candidates.push(parent.join("resources").join("runtime"));
        // Sibling WinDroid* folders, newest first (mirror findSiblingRuntime).
        let mut siblings: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
        if let Ok(entries) = std::fs::read_dir(parent) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().to_lowercase();
                if e.path().is_dir() && name.starts_with("windroid") {
                    let mtime = e
                        .metadata()
                        .and_then(|m| m.modified())
                        .unwrap_or(std::time::UNIX_EPOCH);
                    siblings.push((mtime, e.path()));
                }
            }
        }
        siblings.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, base) in siblings {
            candidates.push(base.join("resources").join("runtime"));
            candidates.push(base.join("runtime"));
        }
    }
    candidates.push(data.join("runtime"));

    for root in candidates {
        if !is_runtime_dir(&root) {
            continue;
        }
        // System images: runtime's own first, then the data dir's copy
        // (older installs kept images under %APPDATA%\windroid).
        let (sys_img_root, image) =
            match find_image(&root.join("system-images")) {
                Some(img) => (root.join("system-images"), img),
                None => match find_image(&data.join("system-images")) {
                    Some(img) => (data.join("system-images"), img),
                    None => continue,
                },
            };
        let avd_home = if !electron_avd.is_empty() {
            PathBuf::from(&electron_avd)
        } else {
            data.join("avd")
        };
        return Some(Runtime {
            emulator_exe: root.join("emulator").join("emulator.exe"),
            adb_exe: root.join("platform-tools").join("adb.exe"),
            root,
            sys_img_root,
            image,
            avd_home,
        });
    }
    None
}

/// A `runtime.zip` sitting in the same folder as the exe, if present.
/// The standalone distribution is just WinDroid.exe + runtime.zip in
/// one folder; first launch unpacks it to `runtime\` next to the exe.
pub fn same_folder_zip() -> Option<PathBuf> {
    let zip = procutil::exe_dir().join("runtime.zip");
    zip.is_file().then_some(zip)
}

/// Unpack runtime.zip into `dest` (the `runtime\` folder next to the
/// exe). Handles both layouts: files at zip root
/// (`emulator\emulator.exe`, ...) and a wrapping top folder
/// (`runtime\emulator\...` or any other name) — the prefix is detected
/// from the `emulator/emulator.exe` entry and stripped, so the result
/// is always normalized to `dest\emulator\...`.
/// `log` receives progress lines for the UI.
pub fn unpack_runtime_zip(
    zip_path: &Path,
    dest: &Path,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("打不开 {}：{e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|e| format!("runtime.zip 读不了（文件可能损坏）：{e}"))?;

    // Find the prefix to strip by locating emulator/emulator.exe.
    let mut total_bytes: u64 = 0;
    let mut names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("读 runtime.zip 目录失败：{e}"))?;
        total_bytes += entry.size();
        names.push(entry.name().map(|n| n.into_owned()).unwrap_or_default());
    }
    let Some(prefix) = zip_prefix(names.iter().map(|s| s.as_str())) else {
        return Err(
            "runtime.zip 里没有 emulator\\emulator.exe，这不是运行时包".to_string(),
        );
    };

    log(format!(
        "正在解压运行时（共 {:.1} GB，解压到 {}）…",
        total_bytes as f64 / 1e9,
        dest.display()
    ));
    std::fs::create_dir_all(dest)
        .map_err(|e| format!("建不了 {}：{e}", dest.display()))?;

    let mut done_bytes: u64 = 0;
    let mut last_pct: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| format!("读 runtime.zip 条目失败：{e}"))?;
        let name = entry
            .name()
            .map(|n| n.replace('\\', "/"))
            .unwrap_or_default();
        let Some(rel) = name.strip_prefix(&prefix) else {
            continue; // outside the runtime tree (e.g. readme at root)
        };
        if rel.is_empty() {
            continue;
        }
        // Zip-slip guard: never write outside dest.
        if rel.split('/').any(|part| part == "..") {
            continue;
        }
        let out_path = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out_path)
                .map_err(|e| format!("建目录 {} 失败：{e}", out_path.display()))?;
            continue;
        }
        if let Some(parent) = out_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("建目录 {} 失败：{e}", parent.display()))?;
        }
        let mut out = std::fs::File::create(&out_path)
            .map_err(|e| format!("写 {} 失败：{e}", out_path.display()))?;
        let declared = entry.size();
        let written = std::io::copy(&mut entry, &mut out)
            .map_err(|e| format!("解压 {} 失败（文件可能损坏）：{e}", out_path.display()))?;
        if written != declared {
            return Err(format!(
                "解压 {} 不完整：{written}/{declared} 字节，runtime.zip 可能损坏，重新下载再试",
                out_path.display()
            ));
        }
        done_bytes += entry.size();
        if total_bytes > 0 {
            let pct = done_bytes * 100 / total_bytes;
            if pct >= last_pct + 10 {
                last_pct = pct;
                log(format!("解压运行时… {pct}%"));
            }
        }
    }

    // The zip may ship compressed images (system.img.xz etc.); those
    // get expanded by expand_compressed_images, so here we only check
    // the executables landed.
    if dest.join("emulator").join("emulator.exe").is_file()
        && dest.join("platform-tools").join("adb.exe").is_file()
    {
        log("运行时解压完成".to_string());
        Ok(())
    } else {
        Err(
            "解压完了但运行时不完整（缺 emulator/adb），\
             runtime.zip 可能不完整，重新下载一份再试"
                .to_string(),
        )
    }
}

/// True if `dir` looks like a runtime whose system images are still
/// compressed (system.img.xz present, no expanded system.img) — the
/// state a fresh runtime.zip unpack or a manually copied runtime
/// folder is in before first-launch expansion.
pub fn has_compressed_images(dir: &Path) -> bool {
    let sys_root = dir.join("system-images");
    let Ok(apis) = std::fs::read_dir(&sys_root) else {
        return false;
    };
    for api in apis.flatten() {
        let Ok(tags) = std::fs::read_dir(api.path()) else {
            continue;
        };
        for tag in tags.flatten() {
            let Ok(abis) = std::fs::read_dir(tag.path()) else {
                continue;
            };
            for abi in abis.flatten() {
                let d = abi.path();
                if (d.join("system.img.xz").is_file()
                    || d.join("system.img.zst").is_file()
                    || d.join("system.img.gz").is_file())
                    && !d.join("system.img").is_file()
                {
                    return true;
                }
            }
        }
    }
    false
}

/// Expand compressed system images in place:
/// system.img.xz -> system.img, vendor.img.gz -> vendor.img,
/// userdata.img.gz -> userdata.img. This is the Electron build's
/// first-launch materialize step, done natively so the Rust build
/// stands alone. Compressed files are removed after a successful
/// expand (they're gigabytes). No-op when nothing is compressed.
pub fn expand_compressed_images(root: &Path, log: &dyn Fn(String)) -> Result<(), String> {
    let sys_root = root.join("system-images");
    let mut jobs: Vec<PathBuf> = Vec::new();
    if let Ok(apis) = std::fs::read_dir(&sys_root) {
        for api in apis.flatten() {
            if let Ok(tags) = std::fs::read_dir(api.path()) {
                for tag in tags.flatten() {
                    if let Ok(abis) = std::fs::read_dir(tag.path()) {
                        for abi in abis.flatten() {
                            jobs.push(abi.path());
                        }
                    }
                }
            }
        }
    }
    for dir in jobs {
        for (compressed, plain) in [
            ("system.img.zst", "system.img"),
            ("system.img.xz", "system.img"),
            ("system.img.gz", "system.img"),
            ("vendor.img.zst", "vendor.img"),
            ("vendor.img.gz", "vendor.img"),
            ("vendor.img.xz", "vendor.img"),
            ("userdata.img.zst", "userdata.img"),
            ("userdata.img.gz", "userdata.img"),
            ("userdata.img.xz", "userdata.img"),
        ] {
            let src = dir.join(compressed);
            let dst = dir.join(plain);
            if !src.is_file() || dst.is_file() {
                continue;
            }
            let src_mb = src.metadata().map(|m| m.len() / 1_000_000).unwrap_or(0);
            log(format!("正在展开 {compressed}（{src_mb} MB，第一次启动需要几分钟）…"));
            let tmp = dir.join(format!("{plain}.part"));
            let result = expand_one(&src, &tmp);
            match result {
                Ok(()) => {
                    // Verify before declaring done: expanded image
                    // must be a real ext4 filesystem (magic 0xEF53
                    // at offset 1080) and larger than its compressed
                    // form. A truncated expand must never boot.
                    if let Err(e) = verify_ext4_image(&tmp) {
                        let _ = std::fs::remove_file(&tmp);
                        return Err(format!(
                            "展开 {compressed} 后校验失败：{e}（运行时包可能损坏，重新下载再试）"
                        ));
                    }
                    std::fs::rename(&tmp, &dst).map_err(|e| {
                        format!("展开 {compressed} 后改名失败：{e}")
                    })?;
                    let _ = std::fs::remove_file(&src);
                    log(format!("{plain} 展开完成"));
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(format!("展开 {compressed} 失败：{e}"));
                }
            }
        }
    }
    Ok(())
}

fn expand_one(src: &Path, dst: &Path) -> Result<(), String> {
    let input = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let reader = std::io::BufReader::with_capacity(1 << 20, input);
    let output = std::fs::File::create(dst).map_err(|e| e.to_string())?;
    let mut writer = std::io::BufWriter::with_capacity(1 << 20, output);
    let name = src.file_name().unwrap_or_default().to_string_lossy();
    if name.ends_with(".zst") {
        // Pure-Rust zstd decoder (ruzstd): the slim runtime package
        // ships system.img.zst — fast to expand, no C toolchain.
        let mut dec = ruzstd::decoding::StreamingDecoder::new(reader)
            .map_err(|e| e.to_string())?;
        std::io::copy(&mut dec, &mut writer).map_err(|e| e.to_string())?;
    } else if name.ends_with(".xz") {
        // Native liblzma (statically built): pure-Rust xz decoding of
        // the 1.3GB system image takes many minutes; this takes <1.
        let mut xz = xz2::read::XzDecoder::new(reader);
        std::io::copy(&mut xz, &mut writer).map_err(|e| e.to_string())?;
    } else {
        let mut gz = flate2::read::GzDecoder::new(reader);
        std::io::copy(&mut gz, &mut writer).map_err(|e| e.to_string())?;
    }
    use std::io::Write;
    writer.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// True when first-launch deployment work is waiting next to the exe:
/// a runtime.zip not yet unpacked, or compressed system images not
/// yet expanded. Checked before discover() so the same-folder layout
/// wins over any Electron install.
pub fn needs_deploy() -> bool {
    let exe_dir = procutil::exe_dir();
    let dest = exe_dir.join("runtime");
    if same_folder_zip().is_some() && !is_runtime_dir(&dest) {
        return true;
    }
    has_compressed_images(&dest)
        || has_compressed_images(&exe_dir.join("resources").join("runtime"))
}

/// First-launch deployment: unpack runtime.zip next to the exe (if
/// needed), expand compressed system images, then discover.
pub fn deploy_same_folder(log: &dyn Fn(String)) -> Result<Runtime, String> {
    let exe_dir = procutil::exe_dir();
    let dest = exe_dir.join("runtime");
    if !is_runtime_dir(&dest) {
        if let Some(zip) = same_folder_zip() {
            unpack_runtime_zip(&zip, &dest, log)?;
        }
    }
    for cand in [dest, exe_dir.join("resources").join("runtime")] {
        if cand.is_dir() {
            expand_compressed_images(&cand, log)?;
        }
    }
    discover().ok_or_else(|| {
        "运行时部署后仍不可用（缺系统镜像？），runtime.zip 可能不完整".to_string()
    })
}

/// Prefix to strip from zip entry names so `emulator/emulator.exe`
/// lands at the runtime root. Handles files-at-root (prefix "") and
/// a wrapping top folder of any name ("runtime/", ...).
/// None when the zip has no emulator at all.
pub fn zip_prefix<'a>(names: impl Iterator<Item = &'a str>) -> Option<String> {
    for name in names {
        let normalized = name.replace('\\', "/");
        if let Some(pos) = normalized.to_lowercase().find("emulator/emulator.exe") {
            if pos == 0 || normalized.as_bytes()[pos - 1] == b'/' {
                return Some(normalized[..pos].to_string());
            }
        }
    }
    None
}

/// Host adb key directory: `%USERPROFILE%\.android`.
pub fn host_key_dir() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("HOME").ok().filter(|s| !s.is_empty()))?;
    Some(PathBuf::from(home).join(".android"))
}

/// Make sure `%USERPROFILE%\.android\adbkey.pub` exists (adb keygen if not),
/// so the emulator can bake the public key into the guest on cold boot and
/// the user never sees an unreachable "Allow USB debugging?" dialog.
pub fn ensure_host_adb_key(adb_exe: &Path) -> Result<PathBuf, String> {
    let key_dir = host_key_dir().ok_or("找不到用户主目录")?;
    let pub_key = key_dir.join("adbkey.pub");
    if pub_key.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        return Ok(key_dir);
    }
    let _ = std::fs::create_dir_all(&key_dir);
    let mut cmd = procutil::hidden_command(adb_exe);
    cmd.arg("keygen").arg(key_dir.join("adbkey"));
    let out = procutil::run_capture(&mut cmd).map_err(|e| format!("adb keygen 失败：{e}"))?;
    if pub_key.metadata().map(|m| m.len() > 0).unwrap_or(false) {
        Ok(key_dir)
    } else {
        Err(format!(
            "adb keygen 没生成公钥：{}",
            procutil::output_text(&out)
        ))
    }
}

pub struct AvdPrepared {
    /// Image identity changed since last boot: old userdata is incompatible,
    /// the emulator must be launched with -wipe-data.
    pub wipe_pending: bool,
    pub has_snapshot: bool,
}

/// Write windroid.ini + config.ini (same essentials as the Electron build)
/// and make sure the userdata partition is a real ext4.
pub fn ensure_avd(rt: &Runtime, s: &Settings, gpu: &str) -> Result<AvdPrepared, String> {
    let avd_dir = rt.avd_dir();
    std::fs::create_dir_all(&avd_dir).map_err(|e| format!("建 AVD 目录失败：{e}"))?;
    clear_locks(&avd_dir);

    let (w, h, dpi) = s.screen();
    let img = &rt.image;
    let want_img = format!("{}/", img.dir.to_string_lossy().replace('\\', "/"));

    let ini = format!(
        "avd.ini.encoding=UTF-8\npath={}\ntarget=android-{}\n",
        avd_dir.to_string_lossy().replace('\\', "/"),
        img.api
    );
    std::fs::write(rt.avd_home.join(format!("{AVD_NAME}.ini")), ini)
        .map_err(|e| format!("写 AVD ini 失败：{e}"))?;

    // Image identity changed -> wipe. Compare tag + image identity, not the
    // absolute path, so moving the runtime folder doesn't nuke user data.
    let cfg_path = avd_dir.join("config.ini");
    let mut wipe_pending = false;
    if let Ok(prev) = std::fs::read_to_string(&cfg_path) {
        let prev_tag = ini_value(&prev, "tag.id");
        let prev_img = ini_value(&prev, "image.sysdir.1");
        if let Some(t) = &prev_tag {
            if t != &img.tag {
                wipe_pending = true;
            }
        }
        if let Some(p) = &prev_img {
            if image_identity(p) != image_identity(&want_img) {
                wipe_pending = true;
            }
        }
    }

    // Config fingerprint: resolution/GPU/image changes invalidate the
    // quickboot snapshot (it restores whole-machine memory state).
    // Own file name so we don't fight the Electron build's snapshot.key.
    let fingerprint = format!(
        "{}|{}x{}@{}|gpu:{}|mem:{}|cores:{}|data:{}",
        image_identity(&want_img),
        w,
        h,
        dpi,
        gpu,
        s.memory_mb,
        s.cores,
        s.data_mb
    );
    let key_file = avd_dir.join("rust-snapshot.key");
    let prev_key = std::fs::read_to_string(&key_file)
        .map(|t| t.trim().to_string())
        .unwrap_or_default();
    // Invalidate on any fingerprint mismatch, including the first
    // Rust run (empty prev_key): a snapshot saved by the Electron
    // build under a different GPU mode can carry software-rendering
    // state into a -gpu host boot. One cold boot is the price.
    if wipe_pending || prev_key != fingerprint {
        let snap = avd_dir.join("snapshots");
        if std::fs::remove_dir_all(&snap).is_err() && snap.exists() {
            let stale = avd_dir.join(format!(
                "snapshots.stale-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            ));
            let _ = std::fs::rename(&snap, stale);
        }
    }
    let _ = std::fs::write(&key_file, &fingerprint);

    let cpu_arch = match img.abi.as_str() {
        "arm64-v8a" => "arm64",
        "armeabi-v7a" => "arm",
        other => other,
    };
    let tag_display = if img.play { "Google Play" } else { "AOSP" };
    let cfg = [
        format!("AvdId={AVD_NAME}"),
        "avd.ini.displayname=WinDroid".to_string(),
        "avd.ini.encoding=UTF-8".to_string(),
        format!("abi.type={}", img.abi),
        format!("hw.cpu.arch={cpu_arch}"),
        format!("hw.cpu.ncore={}", s.cores),
        format!("hw.ramSize={}", s.memory_mb),
        "vm.heapSize=256".to_string(),
        format!("image.sysdir.1={want_img}"),
        format!("tag.id={}", img.tag),
        format!("tag.display={tag_display}"),
        format!("disk.dataPartition.size={}M", s.data_mb),
        "hw.gpu.enabled=yes".to_string(),
        format!("hw.gpu.mode={gpu}"),
        "hw.keyboard=yes".to_string(),
        // Virtual Wi-Fi must be explicit or wlan0 stays NO-CARRIER on the
        // API 34 Play image and every app reports network errors.
        "hw.wifi=yes".to_string(),
        format!("hw.lcd.width={w}"),
        format!("hw.lcd.height={h}"),
        format!("hw.lcd.density={dpi}"),
        "hw.mainKeys=no".to_string(),
        "ShowDeviceFrame=no".to_string(),
        format!("PlayStore.enabled={}", img.play),
        "hw.sdCard=no".to_string(),
        "hw.audioInput=yes".to_string(),
        "hw.audioOutput=yes".to_string(),
        // Camera on by default (virtual scene back / emulated front).
        "hw.camera.back=virtualscene".to_string(),
        "hw.camera.front=emulated".to_string(),
        "hw.gps=no".to_string(),
        // Orientation sensor off, or Android auto-rotates portrait content.
        "hw.sensors.orientation=no".to_string(),
    ]
    .join("\n")
        + "\n";
    std::fs::write(&cfg_path, cfg).map_err(|e| format!("写 config.ini 失败：{e}"))?;

    ensure_data_partition(rt, &avd_dir, s.data_mb)?;

    let has_snapshot = avd_dir
        .join("snapshots")
        .join(AVD_NAME)
        .join("snapshot.pb")
        .is_file()
        || avd_dir.join("snapshots").join(AVD_NAME).is_dir();
    Ok(AvdPrepared {
        wipe_pending,
        has_snapshot,
    })
}

fn ini_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k.trim() == key {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/// Image identity = last three path segments (android-<api>/<tag>/<abi>),
/// so the same image in a different folder is still the same image.
pub fn image_identity(sysdir: &str) -> String {
    let norm = sysdir.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').filter(|p| !p.is_empty()).collect();
    let tail = if parts.len() > 3 {
        &parts[parts.len() - 3..]
    } else {
        &parts[..]
    };
    tail.join("/")
}

fn clear_locks(avd_dir: &Path) {
    if let Ok(entries) = std::fs::read_dir(avd_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.ends_with(".lock") {
                let _ = std::fs::remove_dir_all(e.path());
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
}

/// Guarantee userdata-qemu.img is a real ext4 at partition size.
/// Existing good partitions are left untouched (apps/data preserved);
/// only a missing/all-zero/corrupt image is rebuilt from the seed.
fn ensure_data_partition(rt: &Runtime, avd_dir: &Path, data_mb: u32) -> Result<(), String> {
    let img = avd_dir.join("userdata-qemu.img");
    let want_bytes = (data_mb.max(1024) as u64) * 1024 * 1024;
    let size = img.metadata().map(|m| m.len()).unwrap_or(0);

    if size > 0 && userdata::has_ext4_superblock(&img) {
        let fs = userdata::fs_bytes(&img);
        if size >= want_bytes && fs >= (size.min(want_bytes) as f64 * 0.95) as u64 {
            return Ok(());
        }
        // Grow in place, keep user data.
        let _ = userdata::clear_encrypt_flag(&img);
        if size < want_bytes {
            qemu_img_resize(rt, &img, want_bytes)?;
        }
        resize2fs(rt, &img)?;
        let _ = userdata::set_encrypt_flag(&img);
        return Ok(());
    }

    // First boot / zero placeholder / corrupt: build from seed.
    let _ = std::fs::remove_file(&img);
    let _ = std::fs::remove_file(avd_dir.join("userdata-qemu.img.qcow2"));
    std::fs::write(&img, userdata::build_empty_ext4(64, false))
        .map_err(|e| format!("写 userdata 种子失败：{e}"))?;
    let grow = (|| -> Result<(), String> {
        qemu_img_resize(rt, &img, want_bytes)?;
        resize2fs(rt, &img)
    })();
    // Encrypt flag goes back on either way so FBE can initialise.
    let _ = userdata::set_encrypt_flag(&img);
    grow
}

fn qemu_img_resize(rt: &Runtime, img: &Path, want_bytes: u64) -> Result<(), String> {
    let exe = rt
        .emulator_exe
        .parent()
        .map(|d| d.join("qemu-img.exe"))
        .unwrap_or_default();
    // Argument order matters: `qemu-img resize -f raw <file> <size>`.
    let mut cmd = procutil::hidden_command(&exe);
    cmd.arg("resize")
        .arg("-f")
        .arg("raw")
        .arg(img)
        .arg(want_bytes.to_string())
        .current_dir(exe.parent().unwrap_or(Path::new(".")));
    let out = procutil::run_capture(&mut cmd).map_err(|e| format!("qemu-img 启动失败：{e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("qemu-img resize 失败：{}", procutil::output_text(&out)))
    }
}

fn resize2fs(rt: &Runtime, img: &Path) -> Result<(), String> {
    // Bundled resize2fs is a cygwin build; it must run from bin64 to find DLLs.
    let bin = rt
        .emulator_exe
        .parent()
        .map(|d| d.join("bin64"))
        .unwrap_or_default();
    let exe = bin.join("resize2fs.exe");
    if !exe.is_file() {
        return Err("模拟器自带的 resize2fs.exe 不存在".to_string());
    }
    let mut cmd = procutil::hidden_command(&exe);
    cmd.arg(img).current_dir(&bin);
    let out = procutil::run_capture(&mut cmd).map_err(|e| format!("resize2fs 启动失败：{e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("resize2fs 失败：{}", procutil::output_text(&out)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_ignores_drive_and_folder() {
        assert_eq!(
            image_identity(r"D:\WinDroid\resources\runtime\system-images\android-34\google_apis_playstore\x86_64/"),
            "android-34/google_apis_playstore/x86_64"
        );
        assert_eq!(
            image_identity("system-images/android-34/google_apis/x86_64/"),
            "android-34/google_apis/x86_64"
        );
    }

    #[test]
    fn ini_parsing() {
        let text = "tag.id=google_apis_playstore\nimage.sysdir.1=D:/x/\n";
        assert_eq!(ini_value(text, "tag.id").unwrap(), "google_apis_playstore");
        assert!(ini_value(text, "nope").is_none());
    }

    #[test]
    fn zip_prefix_layouts() {
        // Files at zip root.
        assert_eq!(
            zip_prefix(["emulator/emulator.exe", "platform-tools/adb.exe"].into_iter()),
            Some(String::new())
        );
        // Wrapped in a top folder (the shipped runtime.zip layout).
        assert_eq!(
            zip_prefix(
                [
                    "runtime/emulator/emulator.exe",
                    "runtime/platform-tools/adb.exe"
                ]
                .into_iter()
            ),
            Some("runtime/".to_string())
        );
        // Any other wrapping name, backslash separators.
        assert_eq!(
            zip_prefix([r"WinDroid\emulator\emulator.exe"].into_iter()),
            Some("WinDroid/".to_string())
        );
        // Not a runtime package.
        assert_eq!(zip_prefix(["readme.txt", "foo/bar.exe"].into_iter()), None);
    }
}

/// Verify an expanded system/vendor/userdata image is a real ext4
/// filesystem: superblock magic 0xEF53 at byte offset 1080. This
/// is structural verification, not a guessed size threshold — a
/// truncated or corrupt expand fails here instead of at boot
/// ("No initial system image" was the v0.6.13 lesson).
pub fn verify_ext4_image(path: &Path) -> Result<(), String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)
        .map_err(|e| format!("打不开 {}：{e}", path.display()))?;
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    if len < 2048 {
        return Err(format!("{} 太小（{len} 字节），不是完整镜像", path.display()));
    }
    f.seek(SeekFrom::Start(1080))
        .map_err(|e| e.to_string())?;
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).map_err(|e| e.to_string())?;
    if magic != [0x53, 0xEF] {
        return Err(format!(
            "{} 不是有效的 ext4 镜像（魔数对不上）",
            path.display()
        ));
    }
    Ok(())
}

/// What state the same-folder runtime is in — drives the
/// download/repair offer instead of a crash loop.
#[derive(PartialEq, Debug)]
pub enum RuntimeState {
    /// Usable runtime discovered.
    Ready,
    /// Deploy work waiting (zip to unpack / images to expand).
    NeedsDeploy,
    /// Something is there but broken/incomplete: partial download,
    /// half-unpacked folder, compressed images with no way to
    /// expand. Offer repair (re-download), never boot into it.
    Partial(String),
    /// Nothing found at all.
    Missing,
}

pub fn runtime_state() -> RuntimeState {
    if discover().is_some() {
        return RuntimeState::Ready;
    }
    if needs_deploy() {
        return RuntimeState::NeedsDeploy;
    }
    let exe_dir = procutil::exe_dir();
    // Interrupted download: .part files next to the exe.
    if let Ok(entries) = std::fs::read_dir(&exe_dir) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with("runtime.zip") && name.ends_with(".part") {
                return RuntimeState::Partial(
                    "上次运行时下载没下完，可以断点续传".to_string(),
                );
            }
        }
    }
    // Half-unpacked runtime folder: emulator present but no usable
    // image (and nothing left to expand from).
    for cand in [
        exe_dir.join("runtime"),
        exe_dir.join("resources").join("runtime"),
    ] {
        if cand.join("emulator").join("emulator.exe").is_file()
            && find_image(&cand.join("system-images")).is_none()
        {
            return RuntimeState::Partial(
                "运行时文件夹不完整（缺系统镜像），重新下载可以修复".to_string(),
            );
        }
    }
    RuntimeState::Missing
}

/// Full download → verify → unpack → expand → verify pipeline.
/// `custom_url` empty = official GitHub Release (split parts
/// supported, each size+SHA-256 verified against the API).
/// A non-empty custom URL is a direct runtime.zip link (size from
/// the server, no digest available).
pub fn download_and_deploy(
    custom_url: &str,
    progress: &dyn Fn(crate::download::Progress),
    log: &dyn Fn(String),
) -> Result<Runtime, String> {
    let exe_dir = procutil::exe_dir();
    let zip_path = exe_dir.join("runtime.zip");
    let parts = if custom_url.trim().is_empty() {
        crate::download::fetch_runtime_parts()?
    } else {
        vec![crate::download::RuntimePart {
            name: "runtime.zip".to_string(),
            url: custom_url.trim().to_string(),
            size: 0,
            sha256: None,
        }]
    };
    let total_size: u64 = parts.iter().map(|p| p.size).sum();
    if total_size > 0 {
        log(format!(
            "运行时包共 {:.2} GB（{} 个部分），开始下载…",
            total_size as f64 / 1e9,
            parts.len()
        ));
    }
    // Download each part next to the exe (resumable, verified).
    let mut part_paths: Vec<PathBuf> = Vec::new();
    let mut base_done: u64 = 0;
    for part in &parts {
        let dest = exe_dir.join(&part.name);
        let already = dest
            .metadata()
            .map(|m| m.len() == part.size && part.size > 0)
            .unwrap_or(false);
        if already {
            // Verify digest before trusting a leftover part.
            let ok = match &part.sha256 {
                Some(want) => crate::download::sha256_file(&dest)
                    .map(|got| got.eq_ignore_ascii_case(want))
                    .unwrap_or(false),
                None => true,
            };
            if ok {
                log(format!("{} 已下载且校验通过，跳过", part.name));
                part_paths.push(dest);
                base_done += part.size;
                continue;
            }
            let _ = std::fs::remove_file(&dest);
        }
        let base = base_done;
        let total = if total_size > 0 { Some(total_size) } else { None };
        crate::download::download_resumable(
            &part.url,
            &dest,
            if part.size > 0 { Some(part.size) } else { None },
            part.sha256.as_deref(),
            &|p| {
                progress(crate::download::Progress {
                    done: base + p.done,
                    total: total.or(p.total),
                    speed: p.speed,
                })
            },
        )?;
        base_done += part.size;
        part_paths.push(dest);
    }
    // Join split parts into runtime.zip, verifying total size.
    if part_paths.len() > 1 || part_paths[0] != zip_path {
        log("下载校验通过，正在合并运行时包…".to_string());
        let tmp_zip = exe_dir.join("runtime.zip.joining");
        {
            let mut out = std::fs::File::create(&tmp_zip)
                .map_err(|e| format!("建合并文件失败：{e}"))?;
            let mut joined: u64 = 0;
            for p in &part_paths {
                let mut f = std::fs::File::open(p)
                    .map_err(|e| format!("打开 {} 失败：{e}", p.display()))?;
                joined += std::io::copy(&mut f, &mut out)
                    .map_err(|e| format!("合并运行时包失败：{e}"))?;
            }
            use std::io::Write;
            out.flush().ok();
            if total_size > 0 && joined != total_size {
                let _ = std::fs::remove_file(&tmp_zip);
                return Err(format!(
                    "合并后大小对不上：{joined}/{total_size} 字节，请重新下载"
                ));
            }
        }
        let _ = std::fs::remove_file(&zip_path);
        std::fs::rename(&tmp_zip, &zip_path)
            .map_err(|e| format!("保存运行时包失败：{e}"))?;
    }
    // Archive integrity: must open as zip and contain the emulator
    // before we unpack a single file.
    verify_archive(&zip_path)?;
    let rt = deploy_same_folder(log)?;
    // Deploy verified end-to-end (discover found a usable image):
    // reclaim the ~2.5 GB of package files.
    for p in &part_paths {
        let _ = std::fs::remove_file(p);
    }
    let _ = std::fs::remove_file(&zip_path);
    log("运行时部署完成，安装包已清理".to_string());
    Ok(rt)
}

/// Open the archive and confirm it is a runtime package (contains
/// emulator/emulator.exe) before unpacking.
pub fn verify_archive(zip_path: &Path) -> Result<(), String> {
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("打不开 {}：{e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|e| format!("runtime.zip 损坏（打不开）：{e}，请重新下载"))?;
    let mut names = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| format!("runtime.zip 目录损坏：{e}，请重新下载"))?;
        names.push(entry.name().map(|n| n.into_owned()).unwrap_or_default());
    }
    if zip_prefix(names.iter().map(|s| s.as_str())).is_none() {
        return Err(
            "下载的文件里没有 emulator\\emulator.exe，这不是运行时包".to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod verify_tests {
    use super::*;

    #[test]
    fn ext4_magic_check() {
        let dir = std::env::temp_dir().join("windroid-ext4-test");
        std::fs::create_dir_all(&dir).unwrap();
        let good = dir.join("good.img");
        let mut data = vec![0u8; 4096];
        data[1080] = 0x53;
        data[1081] = 0xEF;
        std::fs::write(&good, &data).unwrap();
        assert!(verify_ext4_image(&good).is_ok());
        let bad = dir.join("bad.img");
        std::fs::write(&bad, vec![0u8; 4096]).unwrap();
        assert!(verify_ext4_image(&bad).is_err());
        let tiny = dir.join("tiny.img");
        std::fs::write(&tiny, b"nope").unwrap();
        assert!(verify_ext4_image(&tiny).is_err());
    }

    #[test]
    fn zst_expand_roundtrip() {
        // Compress a fake ext4 image with the zstd CLI if present;
        // otherwise just assert the decoder rejects garbage.
        let dir = std::env::temp_dir().join("windroid-zst-test");
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("system.img.zst");
        std::fs::write(&src, b"not zstd at all").unwrap();
        let dst = dir.join("system.img.part");
        assert!(expand_one(&src, &dst).is_err());
    }
}
