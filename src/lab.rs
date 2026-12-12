//! Lab （实验室） features: Magisk one-click root, shared folder
//! sync, render-quality application. Google-environment / audio /
//! camera / Vulkan switches live in settings + runtime/emulator
//! config; this module owns the parts that act on a running guest.

use crate::adb::Adb;
use crate::i18n::{lab_log, log_fill};
use crate::runtime::Runtime;
use std::path::{Path, PathBuf};
use std::time::Duration;

// ---------- Magisk ----------

pub const MAGISK_PKG: &str = "com.topjohnwu.magisk";
/// Official Magisk releases API — the APK is downloaded from
/// topjohnwu's own GitHub release at patch time, never bundled.
const MAGISK_RELEASE_API: &str =
    "https://api.github.com/repos/topjohnwu/Magisk/releases/latest";

/// Patched ramdisk lives next to the runtime root (same place the
/// Electron build kept it, so an existing patch carries over).
pub fn patched_ramdisk_path(rt: &Runtime) -> PathBuf {
    rt.root.join("ramdisk-magisk.img")
}

pub fn patched_ramdisk_ready(rt: &Runtime) -> bool {
    let p = patched_ramdisk_path(rt);
    p.metadata().map(|m| m.len() > 1024 * 1024).unwrap_or(false)
        && sniff_ramdisk(&p)
}

/// Ramdisk magic: gzip / lz4 / cpio newc|odc. A patched ramdisk
/// must be one of these; anything else is a corrupt pull and must
/// never be handed to the emulator.
pub fn sniff_ramdisk(path: &Path) -> bool {
    use std::io::Read;
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut head = [0u8; 6];
    if f.read_exact(&mut head).is_err() {
        return false;
    }
    head[..2] == [0x1f, 0x8b]              // gzip
        || head[..4] == [0x04, 0x22, 0x4d, 0x18] // lz4 frame
        || head[..4] == [0x02, 0x21, 0x4c, 0x18] // lz4 legacy (stock + patched emulator ramdisk)
        || &head == b"070701"              // cpio newc
        || &head == b"070707" // cpio odc
}

/// Emulator launch args for root: `-ramdisk <patched>` when the
/// Lab switch is on and a valid patched ramdisk exists. Empty
/// otherwise — root off / not patched yet boots stock, never
/// bricks the boot.
pub fn magisk_launch_args(rt: &Runtime, enabled: bool) -> Vec<String> {
    if enabled && patched_ramdisk_ready(rt) {
        vec![
            "-ramdisk".to_string(),
            patched_ramdisk_path(rt).to_string_lossy().into_owned(),
        ]
    } else {
        Vec::new()
    }
}

/// Pick the Magisk APK asset (Magisk-vXX.Y.apk) from a GitHub
/// release JSON. Pure function, unit-tested.
pub fn parse_magisk_apk(json: &str) -> Option<(String, u64)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    for a in v.get("assets")?.as_array()? {
        let name = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
        if name.starts_with("Magisk-") && name.ends_with(".apk") {
            let url = a
                .get("browser_download_url")
                .and_then(|u| u.as_str())
                .unwrap_or("")
                .to_string();
            let size = a.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            if !url.is_empty() && size > 0 {
                return Some((url, size));
            }
        }
    }
    None
}

fn fetch_magisk_apk_url() -> Result<(String, u64), String> {
    let mut resp = crate::download::agent()
        .get(MAGISK_RELEASE_API)
        .header("User-Agent", "WinDroid/1.0.0")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let body = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| e.to_string())?;
    parse_magisk_apk(&body).ok_or_else(|| "no Magisk APK asset".to_string())
}

/// Wrap a raw ramdisk in a minimal boot image (header v2, empty
/// kernel). The Magisk app only patches boot images — handing it
/// the emulator's raw lz4-cpio ramdisk.img fails with "Unable to
/// unpack boot image" (verified with Magisk 31.1 + the real
/// ramdisk). This wrapper is what the manual fallback patches;
/// the ramdisk section is extracted back out afterwards.
pub fn wrap_boot_image(ramdisk: &[u8]) -> Vec<u8> {
    const PAGE: usize = 4096;
    let mut hdr = [0u8; 1660];
    hdr[..8].copy_from_slice(b"ANDROID!");
    let put = |hdr: &mut [u8; 1660], off: usize, v: u32| {
        hdr[off..off + 4].copy_from_slice(&v.to_le_bytes());
    };
    put(&mut hdr, 8, 0); // kernel_size
    put(&mut hdr, 12, 0x1000_8000); // kernel_addr
    put(&mut hdr, 16, ramdisk.len() as u32); // ramdisk_size
    put(&mut hdr, 20, 0x1100_0000); // ramdisk_addr
    put(&mut hdr, 36, PAGE as u32); // page_size
    put(&mut hdr, 40, 2); // header_version
    put(&mut hdr, 1644, 1660); // header_size
    let mut out = Vec::with_capacity(PAGE + ramdisk.len() + PAGE);
    out.extend_from_slice(&hdr);
    out.resize(PAGE, 0);
    out.extend_from_slice(ramdisk);
    let total = out.len().div_ceil(PAGE) * PAGE;
    out.resize(total, 0);
    out
}

/// Extract the ramdisk section from a boot image (header v0-v2).
/// Returns None for anything that isn't a plausible boot image.
pub fn extract_boot_ramdisk(boot: &[u8]) -> Option<Vec<u8>> {
    if boot.len() < 1660 || &boot[..8] != b"ANDROID!" {
        return None;
    }
    let get = |off: usize| -> usize {
        u32::from_le_bytes(boot[off..off + 4].try_into().unwrap()) as usize
    };
    let kernel_size = get(8);
    let ramdisk_size = get(16);
    let page = get(36);
    if page == 0 || !page.is_power_of_two() || ramdisk_size == 0 {
        return None;
    }
    let align = |n: usize| n.div_ceil(page) * page;
    let off = page + align(kernel_size);
    let end = off.checked_add(ramdisk_size)?;
    if end > boot.len() {
        return None;
    }
    Some(boot[off..end].to_vec())
}

/// Extract the x86_64 Magisk binaries from the official APK
/// (a zip) into `dir` as magiskboot / magiskinit / magisk /
/// init-ld — the exact files boot_patch.sh uses.
fn extract_magisk_binaries(apk: &Path, dir: &Path) -> Result<(), String> {
    let file = std::fs::File::open(apk).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (entry, out) in [
        ("lib/x86_64/libmagiskboot.so", "magiskboot"),
        ("lib/x86_64/libmagiskinit.so", "magiskinit"),
        ("lib/x86_64/libmagisk.so", "magisk"),
        ("lib/x86_64/libinit-ld.so", "init-ld"),
    ] {
        let mut f = zip.by_name(entry).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut buf).map_err(|e| e.to_string())?;
        if buf.len() < 1024 {
            return Err(format!("{entry} too small"));
        }
        std::fs::write(dir.join(out), buf).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Device-side patch script: the same cpio steps boot_patch.sh
/// runs, driven by magiskboot directly on the raw ramdisk, so no
/// tap inside the Magisk app is needed. Verified end-to-end on
/// the real ramdisk with Magisk 31.1 binaries (cpio test flips
/// stock -> Magisk, lz4_legacy roundtrip identical).
const PATCH_SCRIPT: &str = r#"#!/system/bin/sh
set -e
cd /data/local/tmp/windroid-magisk
chmod 755 magiskboot magisk magiskinit init-ld
rm -f ramdisk.cpio ramdisk.cpio.orig ramdisk-magisk.img verify.cpio config magisk.xz init-ld.xz
./magiskboot decompress ramdisk.img ramdisk.cpio
STATUS=0
./magiskboot cpio ramdisk.cpio test || STATUS=$?
[ "$STATUS" = "0" ] || exit 3
cp ramdisk.cpio ramdisk.cpio.orig
./magiskboot compress=xz magisk magisk.xz
./magiskboot compress=xz init-ld init-ld.xz
printf 'KEEPVERITY=false\nKEEPFORCEENCRYPT=false\nRECOVERYMODE=false\nVENDORBOOT=false\n' > config
PRE=$(./magisk --preinit-device 2>/dev/null || true)
[ -n "$PRE" ] && echo "PREINITDEVICE=$PRE" >> config
KEEPVERITY=false KEEPFORCEENCRYPT=false ./magiskboot cpio ramdisk.cpio \
  'add 0750 init magiskinit' \
  'mkdir 0750 overlay.d' \
  'mkdir 0750 overlay.d/sbin' \
  'add 0644 overlay.d/sbin/magisk.xz magisk.xz' \
  'add 0644 overlay.d/sbin/init-ld.xz init-ld.xz' \
  'patch' \
  'backup ramdisk.cpio.orig' \
  'mkdir 000 .backup' \
  'add 000 .backup/.magisk config'
./magiskboot compress=lz4_legacy ramdisk.cpio ramdisk-magisk.img
./magiskboot decompress ramdisk-magisk.img verify.cpio
STATUS=0
./magiskboot cpio verify.cpio test || STATUS=$?
[ "$STATUS" = "1" ] || exit 4
echo WD_MAGISK_OK
"#;

/// Fully automatic one-click patch (background thread, Android
/// booted). The user clicks the Lab button once; everything else
/// is done for them:
/// 1. Download the official Magisk APK (never bundled), install
///    the manager app, extract magiskboot + binaries from it.
/// 2. Push binaries + stock ramdisk to /data/local/tmp and run
///    the patch script in-device via adb shell (shell user, no
///    root needed, no tap inside Magisk).
/// 3. Pull the patched ramdisk, verify magic + size, save as
///    ramdisk-magisk.img. Next boot with the switch on = root.
/// If the automatic route fails, fall back to the manual route:
/// a wrapped boot.img in /sdcard/Download for the Magisk app to
/// patch, then extract the ramdisk back out host-side.
pub fn magisk_patch(rt: &Runtime, log: &dyn Fn(String)) -> Result<(), String> {
    let l = lab_log();
    let adb = Adb::new(rt);
    if adb.device_state() != "device" || !adb.boot_completed() {
        return Err(log_fill(&l.log_magisk_failed, "error", "Android not running"));
    }
    let stock = rt.image.dir.join("ramdisk.img");
    if !stock.is_file() {
        return Err(log_fill(&l.log_magisk_failed, "error", "ramdisk.img missing"));
    }
    // Official APK: needed for the manager app AND the binaries.
    let apk = crate::settings::data_dir().join("magisk.apk");
    if !apk.is_file() {
        log(l.log_magisk_downloading.clone());
        let (url, size) = fetch_magisk_apk_url()
            .map_err(|e| log_fill(&l.log_magisk_failed, "error", &e))?;
        crate::download::download_resumable(&url, &apk, Some(size), None, &|_| {})
            .map_err(|e| log_fill(&l.log_magisk_failed, "error", &e))?;
    }
    let pm = adb
        .shell(&["pm", "list", "packages", MAGISK_PKG], Duration::from_secs(20))
        .unwrap_or_default();
    if !pm.contains(MAGISK_PKG) {
        log(l.log_magisk_installing.clone());
        adb.install_apk(&apk)
            .map_err(|e| log_fill(&l.log_magisk_failed, "error", e.trim()))?;
    }
    match magisk_patch_auto(rt, &adb, &apk, &stock, log) {
        Ok(()) => Ok(()),
        Err(auto_err) => {
            log(auto_err);
            magisk_patch_manual(rt, &adb, &stock, log)
        }
    }
}

fn save_patched_ramdisk(rt: &Runtime, bytes: &[u8]) -> Result<(), String> {
    let dest = patched_ramdisk_path(rt);
    let tmp = rt.root.join("ramdisk-magisk.img.part");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    let ok = bytes.len() > 1024 * 1024 && sniff_ramdisk(&tmp);
    if !ok {
        let _ = std::fs::remove_file(&tmp);
        return Err("bad patched ramdisk".to_string());
    }
    std::fs::rename(&tmp, &dest).map_err(|e| e.to_string())
}

fn magisk_patch_auto(
    rt: &Runtime,
    adb: &Adb,
    apk: &Path,
    stock: &Path,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let l = lab_log();
    let fail = |e: &str| log_fill(&l.log_magisk_failed, "error", e);
    let dir = crate::settings::data_dir().join("magisk-patch");
    extract_magisk_binaries(apk, &dir).map_err(|e| fail(&e))?;
    std::fs::write(dir.join("patch.sh"), PATCH_SCRIPT).map_err(|e| fail(&e.to_string()))?;
    let remote = "/data/local/tmp/windroid-magisk";
    let _ = adb.shell(
        &["sh", "-c", &format!("mkdir -p {remote}")],
        Duration::from_secs(20),
    );
    for name in ["magiskboot", "magiskinit", "magisk", "init-ld", "patch.sh"] {
        adb.run(
            &[
                "-s",
                &rt.serial(),
                "push",
                &dir.join(name).to_string_lossy(),
                &format!("{remote}/{name}"),
            ],
            Duration::from_secs(120),
        )
        .map_err(|e| fail(e.trim()))?;
    }
    adb.run(
        &[
            "-s",
            &rt.serial(),
            "push",
            &stock.to_string_lossy(),
            &format!("{remote}/ramdisk.img"),
        ],
        Duration::from_secs(120),
    )
    .map_err(|e| fail(e.trim()))?;
    log(l.log_magisk_pushed.clone());
    let out = adb
        .shell(
            &["sh", &format!("{remote}/patch.sh")],
            Duration::from_secs(180),
        )
        .map_err(|e| fail(e.trim()))?;
    if !out.contains("WD_MAGISK_OK") {
        let tail: String = out.chars().rev().take(400).collect::<String>()
            .chars().rev().collect();
        return Err(fail(tail.trim()));
    }
    let tmp = rt.root.join("ramdisk-magisk.img.part");
    adb.run(
        &[
            "-s",
            &rt.serial(),
            "pull",
            &format!("{remote}/ramdisk-magisk.img"),
            &tmp.to_string_lossy(),
        ],
        Duration::from_secs(180),
    )
    .map_err(|e| fail(e.trim()))?;
    let bytes = std::fs::read(&tmp).map_err(|e| fail(&e.to_string()))?;
    let _ = std::fs::remove_file(&tmp);
    save_patched_ramdisk(rt, &bytes).map_err(|e| fail(&e))?;
    log(l.log_magisk_ok.clone());
    Ok(())
}

/// Manual fallback: wrap the ramdisk in a boot image, put it (and
/// the raw ramdisk, for reference) in /sdcard/Download, open
/// Magisk, wait for the user to patch boot.img there, then pull
/// magisk_patched-*.img and extract its ramdisk section.
fn magisk_patch_manual(
    rt: &Runtime,
    adb: &Adb,
    stock: &Path,
    log: &dyn Fn(String),
) -> Result<(), String> {
    let l = lab_log();
    let fail = |e: &str| log_fill(&l.log_magisk_failed, "error", e);
    let ramdisk = std::fs::read(stock).map_err(|e| fail(&e.to_string()))?;
    let boot_path = crate::settings::data_dir().join("boot.img");
    std::fs::write(&boot_path, wrap_boot_image(&ramdisk))
        .map_err(|e| fail(&e.to_string()))?;
    let _ = adb.shell(
        &["sh", "-c", "mkdir -p /sdcard/Download && rm -f /sdcard/Download/magisk_patched-*.img"],
        Duration::from_secs(20),
    );
    for (local, remote) in [
        (boot_path.as_path(), "/sdcard/Download/boot.img"),
        (stock, "/sdcard/Download/ramdisk.img"),
    ] {
        adb.run(
            &["-s", &rt.serial(), "push", &local.to_string_lossy(), remote],
            Duration::from_secs(120),
        )
        .map_err(|e| fail(e.trim()))?;
    }
    log(l.log_magisk_pushed.clone());
    let _ = adb.shell(
        &["monkey", "-p", MAGISK_PKG, "-c", "android.intent.category.LAUNCHER", "1"],
        Duration::from_secs(20),
    );
    log(l.log_magisk_wait_tap.clone());
    let deadline = std::time::Instant::now() + Duration::from_secs(600);
    loop {
        if std::time::Instant::now() > deadline {
            return Err(fail("timeout"));
        }
        std::thread::sleep(Duration::from_secs(5));
        let out = adb
            .shell(
                &["sh", "-c", "ls /sdcard/Download/magisk_patched-*.img 2>/dev/null"],
                Duration::from_secs(20),
            )
            .unwrap_or_default();
        let found = out
            .lines()
            .map(|s| s.trim())
            .find(|s| s.ends_with(".img") && s.contains("magisk_patched-"));
        if let Some(remote) = found {
            let tmp = rt.root.join("magisk-patched-boot.img.part");
            adb.run(
                &["-s", &rt.serial(), "pull", remote, &tmp.to_string_lossy()],
                Duration::from_secs(180),
            )
            .map_err(|e| fail(e.trim()))?;
            let boot = std::fs::read(&tmp).map_err(|e| fail(&e.to_string()))?;
            let _ = std::fs::remove_file(&tmp);
            // Patched boot image -> ramdisk section. If the user
            // somehow produced a raw ramdisk instead, accept it
            // directly when its magic checks out.
            let bytes = extract_boot_ramdisk(&boot).unwrap_or(boot);
            save_patched_ramdisk(rt, &bytes).map_err(|e| fail(&e))?;
            log(l.log_magisk_ok.clone());
            return Ok(());
        }
    }
}

/// After a rooted boot, confirm su actually answers and log it.
pub fn verify_root(rt: &Runtime, log: &dyn Fn(String)) {
    let adb = Adb::new(rt);
    if let Ok(out) = adb.shell(
        &["sh", "-c", "magisk -v 2>/dev/null || su -v 2>/dev/null"],
        Duration::from_secs(20),
    ) {
        let v = out.trim();
        if !v.is_empty() && !v.contains("not found") {
            log(log_fill(&lab_log().log_magisk_root_verified, "version", v));
        }
    }
}

// ---------- Shared folder ----------

pub const SHARED_REMOTE: &str = "/sdcard/WinDroidShared";
const MAX_SHARED_FILE: u64 = 512 * 1024 * 1024;

/// `%USERPROFILE%\WinDroidShared` (Electron build's folder).
pub fn shared_local_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        if !profile.is_empty() {
            return PathBuf::from(profile).join("WinDroidShared");
        }
    }
    crate::settings::data_dir().join("WinDroidShared")
}

#[derive(Clone, Debug, PartialEq)]
pub struct SharedFile {
    pub rel: String,
    pub size: u64,
    pub mtime: i64,
}

fn walk_local(dir: &Path, base: &Path, out: &mut Vec<SharedFile>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = e.path();
        if path.is_dir() {
            walk_local(&path, base, out);
        } else if let Ok(m) = e.metadata() {
            if m.len() <= MAX_SHARED_FILE {
                let rel = path
                    .strip_prefix(base)
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
                    .unwrap_or(name);
                let mtime = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                out.push(SharedFile { rel, size: m.len(), mtime });
            }
        }
    }
}

/// Parse `find /sdcard/WinDroidShared -type f -exec stat -c '%s %Y %n' {} +`
/// output into relative files. Pure, unit-tested.
pub fn parse_remote_stat(text: &str) -> Vec<SharedFile> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.trim().splitn(3, ' ');
        let (Some(size), Some(mtime), Some(path)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let (Ok(size), Ok(mtime)) = (size.parse::<u64>(), mtime.parse::<i64>())
        else {
            continue;
        };
        if size > MAX_SHARED_FILE {
            continue;
        }
        if let Some(rel) = path
            .trim()
            .strip_prefix(SHARED_REMOTE)
            .and_then(|r| r.strip_prefix('/'))
        {
            if !rel.is_empty() && !rel.starts_with('.') {
                out.push(SharedFile {
                    rel: rel.to_string(),
                    size,
                    mtime,
                });
            }
        }
    }
    out
}

/// Sync state: rel -> (size, local_mtime, remote_mtime, dir).
/// Two mtimes are kept (Electron sharer lesson): recording only
/// one makes every round re-pull the same file forever.
type SyncState = std::collections::HashMap<String, (u64, i64, i64, String)>;

fn load_state() -> SyncState {
    let path = crate::settings::data_dir().join("shared-state-rust.json");
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

fn save_state(state: &SyncState) {
    let dir = crate::settings::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string(state) {
        let _ = std::fs::write(dir.join("shared-state-rust.json"), text);
    }
}

/// One two-way sync round. Returns (pushed, pulled).
/// Deletions are NOT propagated (a file deleted on one side is
/// copied back) — same safe semantics as the Electron sharer.
pub fn shared_sync_once(rt: &Runtime) -> Result<(usize, usize), String> {
    let adb = Adb::new(rt);
    if adb.device_state() != "device" {
        return Err("Android not running".to_string());
    }
    let local_dir = shared_local_dir();
    std::fs::create_dir_all(&local_dir).map_err(|e| e.to_string())?;
    let _ = adb.shell(
        &["mkdir", "-p", SHARED_REMOTE],
        Duration::from_secs(20),
    );
    let mut state = load_state();
    let (mut pushed, mut pulled) = (0usize, 0usize);

    // Local -> device
    let mut locals = Vec::new();
    walk_local(&local_dir, &local_dir, &mut locals);
    for f in &locals {
        let changed = match state.get(&f.rel) {
            Some((size, lmtime, _, _)) => {
                *size != f.size || (*lmtime - f.mtime).abs() > 2
            }
            None => true,
        };
        if !changed {
            continue;
        }
        let remote = format!("{SHARED_REMOTE}/{}", f.rel);
        if let Some(parent) = remote.rsplit_once('/').map(|(p, _)| p.to_string()) {
            let _ = adb.shell(&["mkdir", "-p", &parent], Duration::from_secs(20));
        }
        let local = local_dir.join(f.rel.replace('/', "\\"));
        let local_arg = if cfg!(windows) {
            local.to_string_lossy().into_owned()
        } else {
            local_dir.join(&f.rel).to_string_lossy().into_owned()
        };
        adb.run(
            &["-s", &rt.serial(), "push", &local_arg, &remote],
            Duration::from_secs(600),
        )?;
        state.insert(f.rel.clone(), (f.size, f.mtime, 0, "up".to_string()));
        pushed += 1;
    }

    // Device -> local
    let remote_text = adb
        .shell(
            &[
                "sh",
                "-c",
                &format!("find {SHARED_REMOTE} -type f -exec stat -c '%s %Y %n' {{}} + 2>/dev/null"),
            ],
            Duration::from_secs(60),
        )
        .unwrap_or_default();
    for r in parse_remote_stat(&remote_text) {
        let skip = match state.get(&r.rel) {
            Some((size, _, rmtime, dir)) => {
                *size == r.size
                    && ((*rmtime - r.mtime).abs() <= 2 || dir == "up")
            }
            None => false,
        };
        if skip {
            if let Some(entry) = state.get_mut(&r.rel) {
                entry.2 = r.mtime;
            }
            continue;
        }
        let local = local_dir.join(r.rel.replace('/', "\\"));
        if let Some(parent) = local.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let local_arg = if cfg!(windows) {
            local.to_string_lossy().into_owned()
        } else {
            local_dir.join(&r.rel).to_string_lossy().into_owned()
        };
        adb.run(
            &[
                "-s",
                &rt.serial(),
                "pull",
                &format!("{SHARED_REMOTE}/{}", r.rel),
                &local_arg,
            ],
            Duration::from_secs(600),
        )?;
        // Record the pulled file's real local mtime so the next
        // round doesn't push it straight back.
        let lmtime = std::fs::metadata(&local_arg)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        state.insert(r.rel.clone(), (r.size, lmtime, r.mtime, "down".to_string()));
        pulled += 1;
    }
    save_state(&state);
    Ok((pushed, pulled))
}

// ---------- Render quality ----------

/// debug.hwui.renderer value per quality tier. High falls back
/// to skiagl when Vulkan is off (skiavk without Vulkan would
/// just fail over noisily).
pub fn hwui_renderer(quality: usize, vulkan: bool) -> &'static str {
    match quality {
        0 if vulkan => "skiavk",
        2 => "opengl",
        _ => "skiagl",
    }
}

pub fn apply_render_quality(rt: &Runtime, quality: usize, vulkan: bool) {
    let adb = Adb::new(rt);
    let _ = adb.shell(
        &["setprop", "debug.hwui.renderer", hwui_renderer(quality, vulkan)],
        Duration::from_secs(15),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_image_wrap_extract_roundtrip() {
        let ramdisk = vec![0x02, 0x21, 0x4c, 0x18, 1, 2, 3, 4, 5];
        let boot = wrap_boot_image(&ramdisk);
        assert_eq!(&boot[..8], b"ANDROID!");
        assert_eq!(extract_boot_ramdisk(&boot).unwrap(), ramdisk);
        assert!(extract_boot_ramdisk(&ramdisk).is_none());
        assert!(extract_boot_ramdisk(&[]).is_none());
        // Truncated boot image must not extract garbage.
        assert!(extract_boot_ramdisk(&boot[..4100]).is_none());
    }

    #[test]
    fn parse_magisk_asset() {
        let json = r#"{"assets":[
            {"name":"Magisk-v28.1.apk","size":123,"browser_download_url":"https://x/m.apk"},
            {"name":"stub.apk","size":1,"browser_download_url":"https://x/s"}
        ]}"#;
        assert_eq!(
            parse_magisk_apk(json),
            Some(("https://x/m.apk".to_string(), 123))
        );
        assert_eq!(parse_magisk_apk("{}"), None);
    }

    #[test]
    fn parse_remote_files() {
        let text = "100 1700000000 /sdcard/WinDroidShared/a.txt\n\
                    200 1700000001 /sdcard/WinDroidShared/sub/b c.png\n\
                    junk line\n\
                    999999999999 1 /sdcard/WinDroidShared/huge.bin\n";
        let files = parse_remote_stat(text);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].rel, "a.txt");
        assert_eq!(files[1].rel, "sub/b c.png");
        assert_eq!(files[1].size, 200);
    }

    #[test]
    fn hwui_tiers() {
        assert_eq!(hwui_renderer(0, true), "skiavk");
        assert_eq!(hwui_renderer(0, false), "skiagl");
        assert_eq!(hwui_renderer(1, true), "skiagl");
        assert_eq!(hwui_renderer(2, true), "opengl");
    }

    #[test]
    fn sniff_magics() {
        let dir = std::env::temp_dir().join("windroid-lab-test");
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("r.img");
        std::fs::write(&p, [0x1f, 0x8b, 8, 0, 0, 0]).unwrap();
        assert!(sniff_ramdisk(&p));
        std::fs::write(&p, b"070701rest").unwrap();
        assert!(sniff_ramdisk(&p));
        std::fs::write(&p, b"not a ramdisk").unwrap();
        assert!(!sniff_ramdisk(&p));
        // lz4 legacy: the emulator ramdisk format, stock and patched.
        std::fs::write(&p, [0x02, 0x21, 0x4c, 0x18, 0, 0]).unwrap();
        assert!(sniff_ramdisk(&p));
    }
}
