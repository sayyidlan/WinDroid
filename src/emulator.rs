//! Emulator process lifecycle: build args, spawn, wait for boot,
//! GPU fallback, graceful stop. Mirrors the Electron build's emulator.js
//! essentials (see comments for the traps already paid for there).

use crate::adb::Adb;
use crate::procutil;
use crate::runtime::{self, Runtime, ADB_SERVER_PORT, AVD_NAME, EMULATOR_PORT};
use crate::settings::{Settings, GPU_MODES};
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Where emulator stdout/stderr land, so an early exit has a diagnosable
/// reason instead of a bare exit status. Truncated on every spawn attempt,
/// so the file always shows the most recent try.
pub fn emulator_log_path() -> PathBuf {
    crate::settings::data_dir().join("rust-emulator.log")
}

/// Last few non-empty lines of the emulator log, for error messages.
pub fn emulator_log_tail(max_lines: usize) -> String {
    let Ok(text) = std::fs::read_to_string(emulator_log_path()) else {
        return String::new();
    };
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let start = lines.len().saturating_sub(max_lines);
    lines[start..].join("\n")
}

pub struct RunningEmulator {
    pub child: Child,
    pub gpu: String,
}

/// Emulator command-line args. Windowed on purpose: without per-app window
/// embedding (TODO), the emulator's own window IS the Android screen.
pub fn build_args(
    s: &Settings,
    gpu: &str,
    wipe: bool,
    has_snapshot: bool,
) -> Vec<String> {
    let (w, h, _dpi) = s.screen();
    let mut args: Vec<String> = vec![
        "-avd".into(),
        AVD_NAME.into(),
        "-port".into(),
        EMULATOR_PORT.to_string(),
        "-no-boot-anim".into(),
        "-no-metrics".into(),
        // A leftover crash report makes the emulator show a consent modal
        // and never boot; disable crash reporting outright.
        "-crash-report-mode".into(),
        "disabled".into(),
        "-gpu".into(),
        gpu.into(),
        "-memory".into(),
        s.memory_mb.to_string(),
        "-cores".into(),
        s.cores.to_string(),
        // QEMU user-mode NAT, no virtual NIC on the Windows side.
        "-netdelay".into(),
        "none".into(),
        "-netspeed".into(),
        "full".into(),
        // -prop persist.sys.locale is ignored by the emulator; this is the
        // official switch that actually changes the system language.
        "-change-locale".into(),
        "zh-CN".into(),
        "-dns-server".into(),
        "223.5.5.5,119.29.29.29".into(),
        "-skin".into(),
        format!("{w}x{h}"),
    ];
    // Snapshot rules (Electron build, learned the hard way):
    // - Only pass -snapshot when one really exists, else qemu waits forever
    //   for memory state that isn't there.
    // - Use -no-snapshot-load (not -no-snapshot) for cold boots: it still
    //   SAVES a snapshot on exit, so the next boot is fast. -no-snapshot
    //   disables saving too and pops "Snapshots have been disabled".
    if wipe {
        args.push("-no-snapshot-load".into());
        args.push("-wipe-data".into());
    } else if has_snapshot {
        args.push("-snapshot".into());
        args.push(AVD_NAME.into());
    } else {
        args.push("-no-snapshot-load".into());
    }
    args
}

fn emulator_env(rt: &Runtime) -> Vec<(String, String)> {
    let mut env = vec![
        (
            "ANDROID_SDK_ROOT".to_string(),
            rt.root.to_string_lossy().into_owned(),
        ),
        (
            "ANDROID_HOME".to_string(),
            rt.root.to_string_lossy().into_owned(),
        ),
        (
            "ANDROID_AVD_HOME".to_string(),
            rt.avd_home.to_string_lossy().into_owned(),
        ),
        (
            "ANDROID_EMULATOR_HOME".to_string(),
            rt.avd_home.to_string_lossy().into_owned(),
        ),
        (
            "ANDROID_ADB_SERVER_PORT".to_string(),
            ADB_SERVER_PORT.to_string(),
        ),
        ("ANDROID_EMULATOR_USE_SYSTEM_LIBS".to_string(), String::new()),
    ];
    // Auth: the emulator only looks for the host public key under
    // ANDROID_SDK_HOME/.android or ADB_VENDOR_KEYS. Without these the key
    // is never baked into the guest and adb stays unauthorized forever.
    if let Some(key_dir) = runtime::host_key_dir() {
        if key_dir.is_dir() {
            env.push((
                "ADB_VENDOR_KEYS".to_string(),
                key_dir.to_string_lossy().into_owned(),
            ));
        }
        if let Some(home) = key_dir.parent() {
            env.push((
                "ANDROID_SDK_HOME".to_string(),
                home.to_string_lossy().into_owned(),
            ));
        }
    }
    env
}

fn spawn_emulator(
    rt: &Runtime,
    s: &Settings,
    gpu: &str,
    wipe: bool,
    has_snapshot: bool,
) -> Result<Child, String> {
    let args = build_args(s, gpu, wipe, has_snapshot);
    let mut cmd = procutil::hidden_command(&rt.emulator_exe);
    cmd.args(&args)
        .current_dir(
            rt.emulator_exe
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from(".")),
        )
        .stdin(Stdio::null());
    // Capture output to the log file; fall back to null if it can't open.
    let log_file = std::fs::create_dir_all(crate::settings::data_dir())
        .ok()
        .and_then(|_| {
            std::fs::OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(emulator_log_path())
                .ok()
        });
    match log_file {
        Some(f) => {
            if let Ok(f2) = f.try_clone() {
                cmd.stdout(Stdio::from(f)).stderr(Stdio::from(f2));
            } else {
                cmd.stdout(Stdio::from(f)).stderr(Stdio::null());
            }
        }
        None => {
            cmd.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    for (k, v) in emulator_env(rt) {
        cmd.env(k, v);
    }
    cmd.spawn()
        .map_err(|e| format!("启动模拟器失败：{e}"))
}

/// GPU fallback chain: the user's choice first, then the standard order.
pub fn gpu_chain(preferred: &str) -> Vec<String> {
    let mut chain = vec![preferred.to_string()];
    for g in GPU_MODES {
        if g != preferred {
            chain.push(g.to_string());
        }
    }
    chain
}

/// Start the runtime and wait until Android has booted.
/// `log` receives human-readable progress lines for the UI.
pub fn start(
    rt: &Runtime,
    s: &Settings,
    log: &dyn Fn(String),
    cancel: &AtomicBool,
) -> Result<RunningEmulator, String> {
    runtime::ensure_host_adb_key(&rt.adb_exe)?;
    let adb = Adb::new(rt);

    // Already running (e.g. left over from the Electron build)? Adopt it:
    // if adb says the device is up and booted, don't spawn a second one.
    if adb.device_state() == "device" && adb.boot_completed() {
        log("检测到模拟器已经在运行，直接接管".to_string());
        if let Some(r) = adb.renderer_info() {
            log(format!("实际渲染：{r}"));
        }
        // No child of ours to track; spawn a harmless placeholder is wrong,
        // so represent adoption with the adb server kill path on stop.
        // We use a dummy child (cmd /c exit) purely as a handle.
        let dummy = procutil::hidden_command(std::path::Path::new("cmd"))
            .args(["/C", "exit"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        return Ok(RunningEmulator {
            child: dummy,
            gpu: s.gpu.clone(),
        });
    }

    let chain = gpu_chain(&s.gpu);
    let chain_len = chain.len();
    let mut last_err = String::new();
    for (attempt, gpu) in chain.into_iter().enumerate() {
        if cancel.load(Ordering::SeqCst) {
            return Err("启动已取消".to_string());
        }
        let prepared = runtime::ensure_avd(rt, s, &gpu)?;
        let wipe = prepared.wipe_pending;
        log(format!(
            "启动模拟器（GPU: {gpu}{}）…",
            if wipe { "，首次/换镜像需重置数据" } else { "" }
        ));
        let mut child = spawn_emulator(rt, s, &gpu, wipe, prepared.has_snapshot)?;
        match wait_boot(&adb, &mut child, Duration::from_secs(240), log, cancel) {
            Ok(()) => {
                // -gpu host can silently fall back to SwiftShader/
                // lavapipe (host Vulkan/GL probing failure, snapshot
                // saved under software rendering, ...). The process
                // boots fine, so exit-code-based fallback never fires
                // and the user just feels lag. Check the actual
                // renderer and, if a hardware mode landed on software,
                // move down the chain instead of accepting it.
                if let Some(line) = emulator_log_tail(60)
                    .lines()
                    .find(|l| l.contains("emuglConfig_init"))
                {
                    log(line.trim().to_string());
                }
                let renderer = adb.renderer_info();
                match &renderer {
                    Some(r) => log(format!("实际渲染：{r}")),
                    None => log("未能确认实际渲染后端".to_string()),
                }
                let software_fallback = crate::adb::is_hardware_gpu_mode(&gpu)
                    && renderer.as_deref().map(crate::adb::classify_renderer)
                        == Some(crate::adb::RendererKind::Software);
                if software_fallback
                    && attempt + 1 < chain_len
                    && !cancel.load(Ordering::SeqCst)
                {
                    log(format!(
                        "GPU {gpu} 实际跑的是软件渲染，换下一个后端重试…"
                    ));
                    procutil::kill_tree(child.id());
                    let _ = procutil::wait_child(&mut child, Duration::from_secs(10));
                    adb.kill_server();
                    continue;
                }
                if software_fallback {
                    log(
                        "警告：当前是软件渲染，会比较卡；可在设置里换 GPU 模式后重启安卓"
                            .to_string(),
                    );
                }
                log(format!("安卓已就绪（GPU: {gpu}）"));
                return Ok(RunningEmulator { child, gpu });
            }
            Err(e) => {
                last_err = e;
                log(format!("GPU {gpu} 启动失败：{last_err}"));
                // Make sure this attempt is fully dead before the next one,
                // or the AVD lock blocks the retry.
                procutil::kill_tree(child.id());
                let _ = procutil::wait_child(&mut child, Duration::from_secs(10));
                adb.kill_server();
                if cancel.load(Ordering::SeqCst) {
                    // User closed the window mid-boot; don't burn minutes
                    // retrying other GPU backends.
                    break;
                }
                if attempt == 0 && last_err.contains("unauthorized") {
                    // Auth disease is not a GPU problem; retrying other
                    // backends just burns minutes. Surface it directly.
                    break;
                }
            }
        }
    }
    Err(format!("模拟器启动失败：{last_err}"))
}

fn wait_boot(
    adb: &Adb,
    child: &mut Child,
    timeout: Duration,
    log: &dyn Fn(String),
    cancel: &AtomicBool,
) -> Result<(), String> {
    let start = Instant::now();
    let mut last_state = String::new();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err("启动已取消".to_string());
        }
        if let Ok(Some(status)) = child.try_wait() {
            let tail = emulator_log_tail(6);
            return Err(if tail.is_empty() {
                format!("模拟器进程提前退出（{status}）")
            } else {
                format!("模拟器进程提前退出（{status}），日志尾巴：\n{tail}")
            });
        }
        let state = adb.device_state();
        if state != last_state && !state.is_empty() {
            log(format!("adb 状态：{state}"));
            last_state = state.clone();
        }
        if state == "device" && adb.boot_completed() {
            return Ok(());
        }
        if start.elapsed() >= timeout {
            return Err(match state.as_str() {
                "unauthorized" => {
                    "adb 未授权（unauthorized）：旧快照/数据里存了未授权状态。\
                     先用 Electron 版的「一键修复授权」修一次，或清空安卓数据后重试"
                        .to_string()
                }
                "offline" => {
                    "adb 一直 offline：多半是旧快照里的未授权状态，\
                     清空安卓数据或用 Electron 版修复授权后重试"
                        .to_string()
                }
                _ => format!(
                    "等待安卓开机超时（adb 状态：{}），日志在 {}",
                    if state.is_empty() { "无设备" } else { &state },
                    emulator_log_path().display()
                ),
            });
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Graceful stop: adb emu kill (saves snapshot), wait, then force-kill tree.
pub fn stop(rt: &Runtime, running: &mut RunningEmulator) {
    let adb = Adb::new(rt);
    adb.emu_kill();
    if !procutil::wait_child(&mut running.child, Duration::from_secs(12)) {
        procutil::kill_tree(running.child.id());
        let _ = procutil::wait_child(&mut running.child, Duration::from_secs(5));
    }
    // Sweep anything of ours still standing (qemu child, adb server).
    procutil::sweep_own_processes(&rt.root, AVD_NAME, &rt.adb_exe);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_snapshot_rules() {
        let s = Settings::default();
        let cold = build_args(&s, "host", false, false);
        assert!(cold.contains(&"-no-snapshot-load".to_string()));
        assert!(!cold.contains(&"-snapshot".to_string()));
        assert!(!cold.contains(&"-no-snapshot".to_string()));

        let warm = build_args(&s, "host", false, true);
        assert!(warm.contains(&"-snapshot".to_string()));

        let wipe = build_args(&s, "software", true, true);
        assert!(wipe.contains(&"-wipe-data".to_string()));
        assert!(wipe.contains(&"-no-snapshot-load".to_string()));
    }

    #[test]
    fn args_essentials() {
        let s = Settings::default();
        let args = build_args(&s, "host", false, false);
        for needle in ["-avd", "windroid", "-no-boot-anim", "-gpu", "host", "-skin", "1080x1920"] {
            assert!(args.iter().any(|a| a == needle), "missing {needle}");
        }
    }

    #[test]
    fn gpu_chain_starts_with_preferred() {
        assert_eq!(gpu_chain("swangle")[0], "swangle");
        assert_eq!(gpu_chain("host"), vec!["host", "angle_indirect", "swangle", "software"]);
    }
}
