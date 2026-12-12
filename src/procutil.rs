//! Process helpers: spawn without flashing console windows, kill trees,
//! and the exit sweep that only ever kills *our own* VM processes
//! (mirrors the Electron build's exit-cleanup.js rules).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

/// A Command that never flashes a black console box on Windows.
pub fn hidden_command(program: &Path) -> Command {
    let mut cmd = Command::new(program); #[allow(unused_mut)]
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn run_capture(cmd: &mut Command) -> std::io::Result<Output> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
}

pub fn output_text(out: &Output) -> String {
    let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
    let err = String::from_utf8_lossy(&out.stderr);
    if !err.trim().is_empty() {
        if !s.trim().is_empty() {
            s.push('\n');
        }
        s.push_str(&err);
    }
    s.trim().to_string()
}

/// taskkill /PID <pid> /T /F — whole tree, no leftovers.
pub fn kill_tree(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    let mut cmd = hidden_command(Path::new("taskkill"));
    cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
    let _ = run_capture(&mut cmd);
}

#[derive(Debug, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub path: String,
    pub cmd: String,
}

fn norm(p: &str) -> String {
    p.replace('/', "\\").to_lowercase()
}

/// Is this process one of *our* VM processes?
/// - adb.exe: only when its exe path is exactly our bundled adb.
/// - qemu-system-*.exe / emulator.exe: exe under our runtime dir, or the
///   command line mentions our runtime dir / AVD name.
/// Anything we can't attribute is left alone.
pub fn is_own_vm_process(
    proc: &ProcInfo,
    runtime_dir: &Path,
    avd_name: &str,
    adb_exe: &Path,
) -> bool {
    let name = proc.name.to_lowercase();
    let is_vm = name == "adb.exe"
        || name == "emulator.exe"
        || (name.starts_with("qemu-system") && name.ends_with(".exe"));
    if !is_vm {
        return false;
    }
    let exe_path = norm(&proc.path);
    let cmd = norm(&proc.cmd);
    let rt = norm(&runtime_dir.to_string_lossy());
    let avd = avd_name.to_lowercase();
    if name == "adb.exe" {
        let own_adb = norm(&adb_exe.to_string_lossy());
        return !own_adb.is_empty() && !exe_path.is_empty() && exe_path == own_adb;
    }
    if !rt.is_empty() && !exe_path.is_empty() {
        let prefix = if rt.ends_with('\\') {
            rt.clone()
        } else {
            format!("{rt}\\")
        };
        if exe_path == rt || exe_path.starts_with(&prefix) {
            return true;
        }
    }
    if !rt.is_empty() && cmd.contains(&rt) {
        return true;
    }
    if !avd.is_empty()
        && (cmd.contains(&format!("-avd {avd}"))
            || cmd.contains(&format!("{avd}.avd"))
            || cmd.contains(&format!("avd {avd}")))
    {
        return true;
    }
    false
}

/// List processes via PowerShell CIM (same source the Electron build uses,
/// because tasklist can't give us command lines).
pub fn list_processes() -> Vec<ProcInfo> {
    let script = "$ProgressPreference='SilentlyContinue'; Get-CimInstance Win32_Process | \
        Where-Object { $_.Name -match '^(qemu-system.*|emulator|adb)\\.exe$' } | \
        Select-Object ProcessId,Name,ExecutablePath,CommandLine | ConvertTo-Json -Compress";
    let mut cmd = hidden_command(Path::new("powershell"));
    cmd.args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", script]);
    let Ok(out) = run_capture(&mut cmd) else {
        return Vec::new();
    };
    parse_cim_processes(&String::from_utf8_lossy(&out.stdout))
}

pub fn parse_cim_processes(text: &str) -> Vec<ProcInfo> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let arr: Vec<serde_json::Value> = match v {
        serde_json::Value::Array(a) => a,
        other => vec![other],
    };
    arr.iter()
        .filter_map(|p| {
            let pid = p.get("ProcessId")?.as_u64()? as u32;
            let name = p.get("Name")?.as_str()?.to_string();
            if pid == 0 || name.is_empty() {
                return None;
            }
            Some(ProcInfo {
                pid,
                name,
                path: p
                    .get("ExecutablePath")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
                cmd: p
                    .get("CommandLine")
                    .and_then(|x| x.as_str())
                    .unwrap_or("")
                    .to_string(),
            })
        })
        .collect()
}

/// Final sweep on exit: kill any of our VM processes still standing.
pub fn sweep_own_processes(runtime_dir: &Path, avd_name: &str, adb_exe: &Path) -> Vec<u32> {
    let mut killed = Vec::new();
    for proc in list_processes() {
        if proc.pid == std::process::id() {
            continue;
        }
        if is_own_vm_process(&proc, runtime_dir, avd_name, adb_exe) {
            kill_tree(proc.pid);
            killed.push(proc.pid);
        }
    }
    killed
}

/// Wait for a child to exit, up to `timeout`; returns true if it exited.
pub fn wait_child(child: &mut Child, timeout: std::time::Duration) -> bool {
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return true,
            Ok(None) => {
                if start.elapsed() >= timeout {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            Err(_) => return true,
        }
    }
}

pub fn exe_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proc(name: &str, path: &str, cmd: &str) -> ProcInfo {
        ProcInfo {
            pid: 1234,
            name: name.into(),
            path: path.into(),
            cmd: cmd.into(),
        }
    }

    #[test]
    fn own_adb_only_exact_path() {
        let rt = Path::new(r"D:\WinDroid\resources\runtime");
        let adb = Path::new(r"D:\WinDroid\resources\runtime\platform-tools\adb.exe");
        assert!(is_own_vm_process(
            &proc("adb.exe", r"D:\WinDroid\resources\runtime\platform-tools\adb.exe", ""),
            rt,
            "windroid",
            adb
        ));
        // Someone else's adb (Android Studio) must never be killed.
        assert!(!is_own_vm_process(
            &proc("adb.exe", r"C:\Android\sdk\platform-tools\adb.exe", ""),
            rt,
            "windroid",
            adb
        ));
    }

    #[test]
    fn own_qemu_by_runtime_or_avd() {
        let rt = Path::new(r"D:\WinDroid\resources\runtime");
        let adb = Path::new(r"D:\WinDroid\resources\runtime\platform-tools\adb.exe");
        assert!(is_own_vm_process(
            &proc(
                "qemu-system-x86_64.exe",
                r"D:\WinDroid\resources\runtime\emulator\qemu\windows-x86_64\qemu-system-x86_64.exe",
                ""
            ),
            rt,
            "windroid",
            adb
        ));
        assert!(is_own_vm_process(
            &proc("emulator.exe", "", r"emulator.exe -avd windroid -port 5554"),
            rt,
            "windroid",
            adb
        ));
        assert!(!is_own_vm_process(
            &proc("emulator.exe", r"C:\Android\sdk\emulator\emulator.exe", "-avd Pixel_8"),
            rt,
            "windroid",
            adb
        ));
        assert!(!is_own_vm_process(
            &proc("chrome.exe", "", "-avd windroid"),
            rt,
            "windroid",
            adb
        ));
    }

    #[test]
    fn parse_cim_single_and_array() {
        let one = r#"{"ProcessId":42,"Name":"adb.exe","ExecutablePath":"C:\\a\\adb.exe","CommandLine":"adb"}"#;
        assert_eq!(parse_cim_processes(one).len(), 1);
        let many = r#"[{"ProcessId":1,"Name":"adb.exe"},{"ProcessId":2,"Name":"emulator.exe"}]"#;
        assert_eq!(parse_cim_processes(many).len(), 2);
        assert!(parse_cim_processes("").is_empty());
        assert!(parse_cim_processes("not json").is_empty());
    }
}
