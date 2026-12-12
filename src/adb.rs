//! Thin wrapper over the bundled adb.exe.
//! Every call pins ANDROID_ADB_SERVER_PORT to our dedicated port and
//! ADB_VENDOR_KEYS to the host key dir, matching the Electron build.

use crate::procutil;
use crate::runtime::{host_key_dir, Runtime, ADB_SERVER_PORT};
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// One launchable app (system or third-party) with its real label.
#[derive(Debug, Clone)]
pub struct AppInfo {
    pub package: String,
    pub label: String,
}

pub struct Adb {
    exe: std::path::PathBuf,
    serial: String,
}

impl Adb {
    pub fn new(rt: &Runtime) -> Self {
        Self {
            exe: rt.adb_exe.clone(),
            serial: rt.serial(),
        }
    }

    fn base(&self) -> Command {
        let mut cmd = procutil::hidden_command(&self.exe);
        cmd.env("ANDROID_ADB_SERVER_PORT", ADB_SERVER_PORT.to_string());
        if let Some(key_dir) = host_key_dir() {
            if key_dir.is_dir() {
                cmd.env("ADB_VENDOR_KEYS", &key_dir);
            }
        }
        cmd
    }

    /// Run adb with a timeout; returns combined stdout+stderr text.
    pub fn run(&self, args: &[&str], timeout: Duration) -> Result<String, String> {
        let mut cmd = self.base();
        cmd.args(args);
        run_with_timeout(cmd, timeout)
    }

    /// `adb -s emulator-5554 shell ...`
    pub fn shell(&self, args: &[&str], timeout: Duration) -> Result<String, String> {
        let mut full: Vec<&str> = vec!["-s", &self.serial, "shell"];
        full.extend_from_slice(args);
        self.run(&full, timeout)
    }

    /// Device state from `adb devices`: "device" / "offline" /
    /// "unauthorized" / "" (not listed).
    pub fn device_state(&self) -> String {
        let Ok(text) = self.run(&["devices"], Duration::from_secs(10)) else {
            return String::new();
        };
        parse_device_state(&text, &self.serial)
    }

    pub fn boot_completed(&self) -> bool {
        self.shell(&["getprop", "sys.boot_completed"], Duration::from_secs(10))
            .map(|t| t.trim() == "1")
            .unwrap_or(false)
    }

    /// ALL launchable apps — system apps included (Chrome, Play
    /// Store, Settings, Gmail… are system packages on the Play
    /// image and `pm list packages -3` hid them, which is why the
    /// list looked empty). Querying MAIN/LAUNCHER activities also
    /// naturally excludes input methods and pure services (the
    /// Pinyin IME has no launcher entry and must not be a tile).
    pub fn list_launchable_packages(&self) -> Result<Vec<String>, String> {
        let text = self.shell(
            &[
                "cmd",
                "package",
                "query-activities",
                "--brief",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
            ],
            Duration::from_secs(30),
        )?;
        if let Some(e) = pm_error(&text) {
            return Err(e);
        }
        let pkgs = parse_launcher_packages(&text);
        if pkgs.is_empty() {
            return Err("query-activities 没返回任何应用".to_string());
        }
        Ok(pkgs)
    }

    /// Real app labels from one `dumpsys package packages` dump
    /// (application-label per package; zh-CN label preferred).
    /// Best-effort: failures just mean fallback names.
    fn app_labels(&self) -> std::collections::HashMap<String, String> {
        let text = self
            .shell(
                &["dumpsys", "package", "packages"],
                Duration::from_secs(60),
            )
            .unwrap_or_default();
        parse_app_labels(&text)
    }

    /// Launchable apps with real labels, sorted by label. Labels
    /// are cached in %APPDATA%\windroid\app-labels.json so repeat
    /// refreshes stay fast and names survive a flaky dumpsys.
    pub fn list_apps(&self) -> Result<(Vec<AppInfo>, Option<AppInfo>), String> {
        let packages = self.list_launchable_packages()?;
        let cache_path = crate::settings::data_dir().join("app-labels.json");
        let mut labels: std::collections::HashMap<String, String> =
            std::fs::read_to_string(&cache_path)
                .ok()
                .and_then(|s| serde_json::from_str(&s).ok())
                .unwrap_or_default();
        let fresh = self.app_labels();
        for (pkg, label) in fresh {
            labels.insert(pkg, label);
        }
        if let Ok(text) = serde_json::to_string(&labels) {
            let _ = std::fs::create_dir_all(crate::settings::data_dir());
            let _ = std::fs::write(&cache_path, text);
        }
        // Input methods are not apps you open: exclude every IME
        // package explicitly (Pinyin has a launcher-ish entry on
        // some images and kept appearing as a tile).
        let imes = self.ime_packages();
        let mut apps: Vec<AppInfo> = packages
            .into_iter()
            .filter(|package| {
                !package.starts_with("com.android.inputmethod.")
                    && !imes.contains(package)
            })
            .map(|package| {
                // Curated known names win over raw dumpsys labels
                // ("Documentsui", "Googlequicksearchbox"…); otherwise
                // the dumpsys label (zh-CN preferred), else fallback.
                let label = known_label(&package)
                    .map(|s| s.to_string())
                    .or_else(|| {
                        labels
                            .get(&package)
                            .filter(|l| {
                                !l.trim().is_empty()
                                    && !l.chars().all(|c| c.is_ascii_digit())
                            })
                            .cloned()
                    })
                    .unwrap_or_else(|| fallback_label(&package));
                AppInfo { package, label }
            })
            .collect();
        apps.sort_by(|a, b| {
            a.label
                .to_lowercase()
                .cmp(&b.label.to_lowercase())
                .then_with(|| a.package.cmp(&b.package))
        });
        // The pinned first tile is the real default launcher by its
        // real name (Lawnchair / Pixel Launcher / …), never 「桌面」.
        // It is removed from the grid so it doesn't appear twice.
        let home = self.default_home_package().map(|pkg| {
            let label = apps
                .iter()
                .find(|a| a.package == pkg)
                .map(|a| a.label.clone())
                .unwrap_or_else(|| fallback_label(&pkg));
            AppInfo {
                package: pkg,
                label,
            }
        });
        if let Some(home) = &home {
            apps.retain(|a| a.package != home.package);
        }
        Ok((apps, home))
    }

    /// list_apps with retries for the post-boot window where the
    /// package service is still coming up.
    pub fn list_apps_retry(
        &self,
    ) -> Result<(Vec<AppInfo>, Option<AppInfo>), String> {
        const ATTEMPTS: u32 = 8;
        let mut last_err = String::new();
        for attempt in 0..ATTEMPTS {
            if attempt > 0 {
                std::thread::sleep(Duration::from_secs(2));
            }
            match self.list_apps() {
                Ok((apps, home)) if !apps.is_empty() => return Ok((apps, home)),
                Ok((_, home)) if attempt == ATTEMPTS - 1 => {
                    return Ok((Vec::new(), home))
                }
                Ok(_) => {}
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Resolve the launcher activity: "com.example/.MainActivity".
    pub fn resolve_activity(&self, package: &str) -> Result<String, String> {
        let text = self.shell(
            &[
                "cmd",
                "package",
                "resolve-activity",
                "--brief",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.LAUNCHER",
                package,
            ],
            Duration::from_secs(20),
        )?;
        parse_resolved_activity(&text)
            .ok_or_else(|| format!("找不到 {package} 的启动界面：{text}"))
    }

    pub fn start_app(&self, package: &str) -> Result<String, String> {
        let component = self.resolve_activity(package)?;
        let text = self.shell(
            &["am", "start", "-n", &component],
            Duration::from_secs(20),
        )?;
        if text.contains("Error") || text.contains("Exception") {
            return Err(format!("启动 {package} 失败：{text}"));
        }
        Ok(component)
    }

    pub fn open_desktop(&self) -> Result<(), String> {
        let text = self.shell(
            &[
                "am",
                "start",
                "-a",
                "android.intent.action.MAIN",
                "-c",
                "android.intent.category.HOME",
            ],
            Duration::from_secs(20),
        )?;
        if text.contains("Error") {
            return Err(format!("打开桌面失败：{text}"));
        }
        Ok(())
    }

    pub fn install_apk(&self, apk: &Path) -> Result<String, String> {
        let mut cmd = self.base();
        cmd.args(["-s", &self.serial, "install", "-r", "-t"])
            .arg(apk);
        // Big APKs over adb can take a while.
        let text = run_with_timeout(cmd, Duration::from_secs(600))?;
        if text.contains("Success") {
            Ok(text)
        } else {
            Err(text)
        }
    }

    pub fn set_font_scale(&self, max: bool) -> Result<(), String> {
        let value = if max { "1.30" } else { "1.00" };
        self.shell(
            &["settings", "put", "system", "font_scale", value],
            Duration::from_secs(15),
        )?;
        Ok(())
    }

    /// Actual GLES renderer string from SurfaceFlinger, e.g.
    /// "GLES: Google (NVIDIA Corporation), ANGLE (NVIDIA, GeForce RTX
    /// 4060 ...)" on host GPU, or "... SwiftShader ..." when the
    /// emulator silently fell back to software rendering. This is the
    /// ground truth the -gpu flag only promises.
    pub fn renderer_info(&self) -> Option<String> {
        let text = self
            .shell(&["dumpsys", "SurfaceFlinger"], Duration::from_secs(30))
            .ok()?;
        parse_renderer(&text)
    }

    fn logcat_tail(&self) -> String {
        self.shell(
            &["logcat", "-d", "-t", "3000"],
            Duration::from_secs(25),
        )
        .unwrap_or_default()
    }

    /// One-shot-per-boot auto-fix for the "android.process.acore
    /// keeps stopping" crash loop (contacts provider, usually stale
    /// data in the shared AVD). Detects repeated acore crashes in
    /// logcat; if found, clears ONLY the system contacts provider
    /// (and, if it still loops, the telephony provider) — never any
    /// user app data. Logs in Chinese via `log`. Returns true if it
    /// acted. Clean boots do nothing and log nothing.
    pub fn fix_acore_crash_loop(&self, log: &dyn Fn(String)) -> bool {
        // Give the crash loop a moment to show itself after boot.
        std::thread::sleep(Duration::from_secs(3));
        let crashes = acore_crash_count(&self.logcat_tail());
        if crashes == 0 {
            return false;
        }
        log(format!(
            "检测到联系人进程（android.process.acore）崩溃 {crashes} 次，正在自动修复…"
        ));
        for (pkg, label) in [
            ("com.android.providers.contacts", "联系人"),
            ("com.android.providers.telephony", "电话"),
        ] {
            // Fresh logcat so the re-check only sees new crashes.
            let _ = self.shell(&["logcat", "-c"], Duration::from_secs(10));
            match self.shell(&["pm", "clear", pkg], Duration::from_secs(30)) {
                Ok(out) if out.contains("Success") => {
                    log(format!("已清除{label}系统数据（{pkg}），等待确认…"));
                }
                Ok(out) => {
                    log(format!("清除{label}系统数据失败：{}", out.trim()));
                    return true;
                }
                Err(e) => {
                    log(format!("清除{label}系统数据失败：{e}"));
                    return true;
                }
            }
            std::thread::sleep(Duration::from_secs(5));
            if acore_crash_count(&self.logcat_tail()) == 0 {
                log("联系人进程崩溃已自动修复，不会再弹了".to_string());
                return true;
            }
            log(format!("清完{label}还在崩，继续下一步…"));
        }
        log("联系人进程仍在崩溃，自动修复没压住；可尝试清空安卓数据".to_string());
        true
    }

    /// Run adb capturing raw stdout bytes (for exec-out binary).
    pub fn run_bytes(&self, args: &[&str], timeout: Duration) -> Result<Vec<u8>, String> {
        let mut cmd = self.base();
        cmd.args(args);
        run_bytes_with_timeout(cmd, timeout)
    }

    /// Current default home (launcher) package, e.g. app.lawnchair
    /// or com.google.android.apps.nexuslauncher.
    pub fn default_home_package(&self) -> Option<String> {
        let text = self
            .shell(
                &[
                    "cmd",
                    "package",
                    "resolve-activity",
                    "--brief",
                    "-a",
                    "android.intent.action.MAIN",
                    "-c",
                    "android.intent.category.HOME",
                ],
                Duration::from_secs(20),
            )
            .ok()?;
        parse_resolved_activity(&text)
            .and_then(|c| c.split('/').next().map(|s| s.to_string()))
    }

    /// Cached icon PNG for a package, if already extracted.
    pub fn cached_icon(package: &str) -> Option<std::path::PathBuf> {
        let path = icon_cache_dir().join(format!("{package}.png"));
        if path.is_file() {
            Some(path)
        } else {
            None
        }
    }

    /// Extract the real launcher icon for a package into the icon
    /// cache (%APPDATA%\windroid\icon-cache\<pkg>.png), normalized
    /// to 96x96 PNG.
    ///
    /// 0.7.4 used device-side `unzip -l | grep ic_launcher`, which
    /// fails for EVERY modern APK: resource names are obfuscated
    /// (verified on the real Lawnchair APK — zero ic_launcher
    /// entries, names like res/s31.xml). Now: pull each APK from
    /// `pm path` (base + splits) and parse Manifest + resources.arsc
    /// host-side (see apkicon.rs). Err carries the reason for the
    /// log panel; caller keeps the letter placeholder on failure.
    pub fn extract_icon(
        &self,
        package: &str,
    ) -> Result<std::path::PathBuf, String> {
        if let Some(cached) = Self::cached_icon(package) {
            return Ok(cached);
        }
        let paths = self.shell(&["pm", "path", package], Duration::from_secs(20))?;
        let apks = parse_pm_paths(&paths);
        if apks.is_empty() {
            return Err(format!("pm path 没返回 APK 路径：{}", paths.trim()));
        }
        let tmp_dir = icon_cache_dir().join("tmp");
        std::fs::create_dir_all(&tmp_dir)
            .map_err(|e| format!("建图标缓存目录失败：{e}"))?;
        let mut last_err = String::new();
        for (i, apk) in apks.iter().enumerate() {
            let local = tmp_dir.join(format!("{package}-{i}.apk"));
            let pull = self.run(
                &[
                    "-s",
                    &self.serial,
                    "pull",
                    apk,
                    &local.to_string_lossy(),
                ],
                Duration::from_secs(120),
            );
            let result = pull.and_then(|_| {
                let bytes = std::fs::read(&local)
                    .map_err(|e| format!("读拉回的 APK 失败：{e}"))?;
                crate::apkicon::icon_from_apk(&bytes)
            });
            let _ = std::fs::remove_file(&local);
            match result {
                Ok(img) => {
                    let img = img.resize(
                        96,
                        96,
                        image::imageops::FilterType::Lanczos3,
                    );
                    let out = icon_cache_dir().join(format!("{package}.png"));
                    img.save(&out)
                        .map_err(|e| format!("保存图标失败：{e}"))?;
                    return Ok(out);
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Is Lawnchair installed in the guest?
    pub fn lawnchair_installed(&self) -> bool {
        self.shell(&["pm", "path", "app.lawnchair"], Duration::from_secs(20))
            .map(|t| t.contains("package:"))
            .unwrap_or(false)
    }

    /// Make Lawnchair the home screen before Android is presented
    /// as ready: install from the pre-downloaded APK if needed
    /// (downloading silently first if the onboarding pre-download
    /// didn't happen / failed), then set it as default home.
    /// Returns true when Lawnchair is the default home afterwards.
    /// Failure is logged, never fatal — boot continues either way.
    pub fn prepare_lawnchair_home(&self, log: &dyn Fn(String)) -> bool {
        if self.lawnchair_installed() {
            let _ = std::fs::remove_file(lawnchair_apk_path());
        } else {
            let apk = lawnchair_apk_path();
            if !apk.is_file() {
                log("正在下载 Lawnchair 桌面…".to_string());
                if let Err(e) = download_lawnchair(&|_| {}) {
                    log(format!(
                        "Lawnchair 下载失败（{e}），先用系统桌面，可在实验室里重试"
                    ));
                    return false;
                }
            }
            match self.install_apk(&apk) {
                Ok(_) => {
                    log("Lawnchair 已安装".to_string());
                    let _ = std::fs::remove_file(&apk);
                }
                Err(e) => {
                    log(format!("Lawnchair 安装失败：{e}"));
                    return false;
                }
            }
        }
        self.ensure_lawnchair_home(log);
        self.default_home_package().as_deref() == Some("app.lawnchair")
    }

    /// Packages providing an InputMethod service (IMEs must never
    /// be app tiles — Pinyin kept showing up). `ime list -a -s`
    /// prints component ids like com.pkg/.ServiceName.
    fn ime_packages(&self) -> std::collections::HashSet<String> {
        let mut out = std::collections::HashSet::new();
        if let Ok(text) =
            self.shell(&["ime", "list", "-a", "-s"], Duration::from_secs(20))
        {
            for line in text.lines() {
                if let Some(pkg) = line.trim().split('/').next() {
                    if pkg.contains('.') {
                        out.insert(pkg.to_string());
                    }
                }
            }
        }
        out
    }

    /// Lawnchair is the chosen launcher. If it's installed but not
    /// the default home (a data reset reverts to Pixel Launcher),
    /// set it as default so the pinned tile is Lawnchair.
    pub fn ensure_lawnchair_home(&self, log: &dyn Fn(String)) {
        let installed = self
            .shell(&["pm", "path", "app.lawnchair"], Duration::from_secs(20))
            .map(|t| t.contains("package:"))
            .unwrap_or(false);
        if !installed {
            return;
        }
        if self.default_home_package().as_deref() == Some("app.lawnchair") {
            return;
        }
        // Resolve Lawnchair's HOME activity component.
        let component = self
            .shell(
                &[
                    "cmd",
                    "package",
                    "resolve-activity",
                    "--brief",
                    "-a",
                    "android.intent.action.MAIN",
                    "-c",
                    "android.intent.category.HOME",
                    "app.lawnchair",
                ],
                Duration::from_secs(20),
            )
            .ok()
            .and_then(|t| parse_resolved_activity(&t));
        let mut done = false;
        if let Some(component) = &component {
            if self
                .shell(
                    &["cmd", "package", "set-home-activity", component],
                    Duration::from_secs(20),
                )
                .is_ok()
            {
                done = true;
            }
        }
        if !done {
            // Role manager route (Android 10+).
            done = self
                .shell(
                    &[
                        "cmd",
                        "role",
                        "add-role-holder",
                        "android.app.role.HOME",
                        "app.lawnchair",
                    ],
                    Duration::from_secs(20),
                )
                .is_ok();
        }
        if done
            && self.default_home_package().as_deref() == Some("app.lawnchair")
        {
            log("已把 Lawnchair 设为默认桌面".to_string());
        } else {
            log("Lawnchair 已安装但没能设为默认桌面（系统拒绝）".to_string());
        }
    }

    /// Graceful emulator shutdown (saves snapshot).
    pub fn emu_kill(&self) {
        let _ = self.run(&["-s", &self.serial, "emu", "kill"], Duration::from_secs(10));
    }

    pub fn kill_server(&self) {
        let _ = self.run(&["kill-server"], Duration::from_secs(10));
    }
}


/// Official Lawnchair release APK (open-source launcher).
pub const LAWNCHAIR_URL: &str = "https://github.com/LawnchairLauncher/lawnchair/releases/download/v15.0.0-beta3.0/Lawnchair.15.0.0.Beta.3.0.apk";

/// Where the pre-downloaded Lawnchair APK waits between onboarding
/// (download) and first boot (install + set default home).
pub fn lawnchair_apk_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("lawnchair.apk")
}

/// Download the Lawnchair APK silently (native HTTP, no console
/// window), reporting integer percent progress. Single-flight: the
/// onboarding pre-download and the first-boot install can race, and
/// two writers on the same .part file would corrupt it — a second
/// caller waits for the first, then reuses the finished APK.
pub fn download_lawnchair(
    progress: &dyn Fn(u8),
) -> Result<std::path::PathBuf, String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DOWNLOADING: AtomicBool = AtomicBool::new(false);
    if DOWNLOADING.swap(true, Ordering::SeqCst) {
        // Someone else is downloading; wait for them (bounded).
        for _ in 0..600 {
            if !DOWNLOADING.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let apk = lawnchair_apk_path();
        if apk.is_file() {
            progress(100);
            return Ok(apk);
        }
        return Err("Lawnchair 下载未完成".to_string());
    }
    let result =
        crate::download::download_to(LAWNCHAIR_URL, &lawnchair_apk_path(), progress);
    DOWNLOADING.store(false, Ordering::SeqCst);
    result
}

pub fn icon_cache_dir() -> std::path::PathBuf {
    crate::settings::data_dir().join("icon-cache")
}

/// All `package:/path/*.apk` lines from `pm path` (base + splits).
pub fn parse_pm_paths(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// First `package:/path/base.apk` line from `pm path`.
pub fn parse_pm_path(text: &str) -> Option<String> {
    text.lines()
        .find_map(|l| l.trim().strip_prefix("package:"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn run_bytes_with_timeout(
    mut cmd: Command,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 adb 失败：{e}"))?;
    let mut out_pipe = child.stdout.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let mut err_pipe = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = std::time::Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if std::time::Instant::now() > deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("adb 超时".to_string());
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(format!("adb 等待失败：{e}")),
        }
    };
    let out = out_thread.join().unwrap_or_default();
    let err = err_thread.join().unwrap_or_default();
    if status.success() && !out.is_empty() {
        Ok(out)
    } else {
        Err(String::from_utf8_lossy(&err).trim().to_string())
    }
}

fn run_with_timeout(mut cmd: Command, timeout: Duration) -> Result<String, String> {
    use std::io::Read;
    use std::process::Stdio;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("启动 adb 失败：{e}"))?;
    // Drain both pipes on reader threads while waiting: reading only
    // after exit deadlocks once output exceeds the pipe buffer (the
    // child blocks on write and never exits).
    let mut out_pipe = child.stdout.take();
    let out_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let mut err_pipe = child.stderr.take();
    let err_thread = std::thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_status)) => {
                let stdout = out_thread.join().unwrap_or_default();
                let stderr = err_thread.join().unwrap_or_default();
                let mut text = String::from_utf8_lossy(&stdout).into_owned();
                let err_text = String::from_utf8_lossy(&stderr);
                if !err_text.trim().is_empty() {
                    if !text.is_empty() && !text.ends_with('\n') {
                        text.push('\n');
                    }
                    text.push_str(&err_text);
                }
                return Ok(text);
            }
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = out_thread.join();
                    let _ = err_thread.join();
                    return Err(format!("adb 命令超时（{} 秒）", timeout.as_secs()));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(format!("adb 等待失败：{e}")),
        }
    }
}

/// Extract the "GLES: ..." line from `dumpsys SurfaceFlinger` output.
pub fn parse_renderer(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.trim())
        .find(|l| l.starts_with("GLES:"))
        .map(|l| l.to_string())
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum RendererKind {
    Hardware,
    Software,
    Unknown,
}

/// Classify a renderer string: SwiftShader/lavapipe/llvmpipe mean the
/// host GPU never engaged, whatever -gpu said. ANGLE on a real GPU
/// vendor (angle_indirect working) counts as hardware.
pub fn classify_renderer(renderer: &str) -> RendererKind {
    let lower = renderer.to_lowercase();
    if lower.contains("swiftshader")
        || lower.contains("lavapipe")
        || lower.contains("llvmpipe")
        || lower.contains("software")
    {
        RendererKind::Software
    } else if lower.contains("nvidia")
        || lower.contains("amd")
        || lower.contains("radeon")
        || lower.contains("intel")
        || lower.contains("angle")
        || lower.contains("gfxstream")
    {
        RendererKind::Hardware
    } else {
        RendererKind::Unknown
    }
}

/// GPU modes that are supposed to use the host GPU. If one of these
/// boots but the renderer is software, the fallback chain should move
/// on to the next backend instead of silently staying laggy.
pub fn is_hardware_gpu_mode(gpu: &str) -> bool {
    matches!(gpu, "host" | "angle_indirect")
}

/// Count android.process.acore crashes in logcat text. Signals:
/// the FATAL EXCEPTION header "Process: android.process.acore",
/// the "keeps stopping" dialog line, and repeated process deaths.
/// One FATAL header is already the crash loop Sayyid sees.
pub fn acore_crash_count(logcat: &str) -> usize {
    let mut fatal = 0;
    let mut deaths = 0;
    for line in logcat.lines() {
        if line.contains("Process: android.process.acore")
            || line.contains("android.process.acore keeps stopping")
        {
            fatal += 1;
        } else if line.contains("android.process.acore")
            && (line.contains("has died") || line.contains("died"))
        {
            deaths += 1;
        }
    }
    if fatal > 0 {
        fatal
    } else if deaths >= 2 {
        deaths
    } else {
        0
    }
}

/// Parse `cmd package query-activities --brief` output: component
/// lines like "com.android.chrome/com.google...Main", deduped to
/// package names, order preserved.
pub fn parse_launcher_packages(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((pkg, activity)) = line.split_once('/') else {
            continue;
        };
        // Component lines have no spaces and a dotted package name.
        if pkg.contains(' ') || activity.contains(' ') || !pkg.contains('.') {
            continue;
        }
        if !out.iter().any(|p| p == pkg) {
            out.push(pkg.to_string());
        }
    }
    out
}

/// Parse `dumpsys package packages`: per-package application-label
/// (zh-CN variant wins over the default label).
pub fn parse_app_labels(
    text: &str,
) -> std::collections::HashMap<String, String> {
    let mut labels = std::collections::HashMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("Package [") {
            current = rest
                .split(']')
                .next()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            continue;
        }
        let Some(pkg) = &current else { continue };
        if let Some(label) = line.strip_prefix("application-label-zh-CN:") {
            let label = label.trim();
            if !label.is_empty() {
                labels.insert(pkg.clone(), label.to_string());
            }
        } else if let Some(label) = line.strip_prefix("application-label:") {
            let label = label.trim();
            if !label.is_empty() {
                labels.entry(pkg.clone()).or_insert_with(|| label.to_string());
            }
        }
    }
    labels
}

/// Curated display names for well-known packages. These win over
/// raw dumpsys labels, which come out as "Documentsui" /
/// "Googlequicksearchbox" on the Play image.
pub fn known_label(package: &str) -> Option<&'static str> {
    Some(match package {
        "com.android.chrome" => "Chrome",
        "com.android.vending" => "Play 商店",
        "com.android.settings" => "设置",
        "com.google.android.gm" => "Gmail",
        "com.google.android.apps.maps" => "地图",
        "com.google.android.youtube" => "YouTube",
        "com.google.android.apps.youtube.music" => "YouTube Music",
        "com.google.android.apps.photos" => "相册",
        "com.google.android.calendar" => "日历",
        "com.google.android.deskclock" => "时钟",
        "com.google.android.calculator" => "计算器",
        "com.android.contacts" => "联系人",
        "com.google.android.contacts" => "通讯录",
        "com.google.android.apps.messaging" => "信息",
        "com.google.android.dialer" => "电话",
        "com.android.camera2" => "相机",
        "com.google.android.apps.docs" => "云端硬盘",
        "com.google.android.documentsui" => "文件",
        "com.android.documentsui" => "文件",
        "com.google.android.googlequicksearchbox" => "Google",
        "com.google.android.apps.nexuslauncher" => "Pixel Launcher",
        "com.android.launcher3" => "Launcher",
        "app.lawnchair" => "Lawnchair",
        "com.tencent.mm" => "微信",
        "com.google.android.apps.wellbeing" => "数字健康",
        "com.google.android.apps.nbu.files" => "文件",
        "com.android.stk" => "SIM 工具包",
        "com.google.android.apps.restore" => "恢复",
        "com.google.android.feedback" => "反馈",
        "com.google.android.apps.turbo" => "设备健康",
        _ => return None,
    })
}

/// Human name when dumpsys gives nothing usable: known table, else
/// the last package segment, capitalized.
pub fn fallback_label(package: &str) -> String {
    if let Some(known) = known_label(package) {
        return known.to_string();
    }
    let last = package.rsplit('.').next().unwrap_or(package);
    let mut chars = last.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => package.to_string(),
    }
}

pub fn parse_device_state(text: &str, serial: &str) -> String {
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        if let (Some(name), Some(state)) = (parts.next(), parts.next()) {
            if name == serial {
                return state.to_string();
            }
        }
    }
    String::new()
}

/// Error text from `pm list packages` when the package service is not
/// up yet (or pm failed some other way); None for a normal listing.
pub fn pm_error(text: &str) -> Option<String> {
    if text.contains("Can't find service")
        || text.contains("Error")
        || text.contains("Exception")
    {
        Some(format!("pm 还没就绪：{}", text.trim()))
    } else {
        None
    }
}

pub fn parse_packages(text: &str) -> Vec<String> {
    let mut pkgs: Vec<String> = text
        .lines()
        .filter_map(|l| l.trim().strip_prefix("package:"))
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    pkgs.sort();
    pkgs.dedup();
    pkgs
}

/// `cmd package resolve-activity --brief` prints e.g.
/// ```text
/// priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true
/// com.tencent.mm/.ui.LauncherUI
/// ```
pub fn parse_resolved_activity(text: &str) -> Option<String> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| l.contains('/') && !l.contains('=') && !l.contains(' '))
        .last()
        .map(|l| l.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_state_parsing() {
        let text = "List of devices attached\nemulator-5554\tdevice\n\n";
        assert_eq!(parse_device_state(text, "emulator-5554"), "device");
        let text = "List of devices attached\nemulator-5554\toffline\n";
        assert_eq!(parse_device_state(text, "emulator-5554"), "offline");
        assert_eq!(parse_device_state("List of devices attached\n", "emulator-5554"), "");
    }

    #[test]
    fn packages_parsing() {
        let text = "package:com.tencent.mm\npackage:com.example.app\n";
        assert_eq!(
            parse_packages(text),
            vec!["com.example.app".to_string(), "com.tencent.mm".to_string()]
        );
        assert!(parse_packages("").is_empty());
    }

    #[test]
    fn pm_not_ready_is_an_error_not_empty_list() {
        // The exact failure right after boot_completed flips to 1.
        assert!(pm_error("cmd: Can't find service: package\n").is_some());
        assert!(pm_error("Error: Could not access the Package Manager").is_some());
        assert!(pm_error("package:com.tencent.mm\n").is_none());
        assert!(pm_error("").is_none());
    }

    #[test]
    fn renderer_parsing_and_classification() {
        let dump = "SurfaceFlinger state:\nGLES: Google (NVIDIA Corporation), ANGLE (NVIDIA, NVIDIA GeForce RTX 4060 Laptop GPU (0x000028A0) Direct3D11 vs_5_0 ps_5_0), OpenGL ES 3.1\n";
        let r = parse_renderer(dump).unwrap();
        assert_eq!(classify_renderer(&r), RendererKind::Hardware);

        let dump = "GLES: Google (Google), SwiftShader Device (Subzero), OpenGL ES 3.1\n";
        let r = parse_renderer(dump).unwrap();
        assert_eq!(classify_renderer(&r), RendererKind::Software);

        assert_eq!(
            classify_renderer("vulkan_mode_selected:lavapipe"),
            RendererKind::Software
        );
        assert_eq!(classify_renderer("GLES: something else"), RendererKind::Unknown);
        assert!(parse_renderer("no renderer here").is_none());
        assert!(is_hardware_gpu_mode("host"));
        assert!(is_hardware_gpu_mode("angle_indirect"));
        assert!(!is_hardware_gpu_mode("swangle"));
        assert!(!is_hardware_gpu_mode("software"));
    }

    #[test]
    #[test]
    fn acore_crash_detection() {
        let clean = "I ActivityManager: Start proc android.process.acore\n";
        assert_eq!(acore_crash_count(clean), 0);
        let fatal = "E AndroidRuntime: FATAL EXCEPTION: main\n\
                     E AndroidRuntime: Process: android.process.acore, PID: 1234\n\
                     E AndroidRuntime: Process: android.process.acore, PID: 1300\n";
        assert_eq!(acore_crash_count(fatal), 2);
        let dialog = "W ActivityManager: android.process.acore keeps stopping\n";
        assert_eq!(acore_crash_count(dialog), 1);
        let deaths = "I ActivityManager: Process android.process.acore (pid 1) has died\n\
                      I ActivityManager: Process android.process.acore (pid 2) has died\n";
        assert_eq!(acore_crash_count(deaths), 2);
        // A single death is not a loop.
        let one = "I ActivityManager: Process android.process.acore (pid 1) has died\n";
        assert_eq!(acore_crash_count(one), 0);
    }

    #[test]
    fn launcher_packages_parsing() {
        let text = "12 activities found:\n  Activity #0:\n    priority=0 preferredOrder=0 match=0x108000\n    com.android.chrome/com.google.android.apps.chrome.Main\n  Activity #1:\n    com.android.vending/com.android.vending.AssetBrowserActivity\n  Activity #2:\n    com.android.chrome/com.google.android.apps.chrome.Main\n";
        assert_eq!(
            parse_launcher_packages(text),
            vec!["com.android.chrome", "com.android.vending"]
        );
        assert!(parse_launcher_packages("No activities found").is_empty());
    }

    #[test]
    fn app_labels_parsing() {
        let text = "Packages:\n  Package [com.android.chrome] (abc):\n    application-label:Chrome\n  Package [com.android.settings] (def):\n    application-label:Settings\n    application-label-zh-CN:设置\n";
        let labels = parse_app_labels(text);
        assert_eq!(labels.get("com.android.chrome").unwrap(), "Chrome");
        // zh-CN wins over the default label.
        assert_eq!(labels.get("com.android.settings").unwrap(), "设置");
        assert_eq!(fallback_label("com.android.vending"), "Play 商店");
        assert_eq!(fallback_label("com.example.coolapp"), "Coolapp");
    }


    #[test]
    fn resolve_activity_parsing() {
        let text = "priority=0 preferredOrder=0 match=0x108000 specificIndex=-1 isDefault=true\ncom.tencent.mm/.ui.LauncherUI\n";
        assert_eq!(
            parse_resolved_activity(text).unwrap(),
            "com.tencent.mm/.ui.LauncherUI"
        );
        assert!(parse_resolved_activity("No activity found").is_none());
    }
}
