//! Settings persistence.
//!
//! Two files are involved:
//! - `%APPDATA%\windroid\settings.json` — written by the Electron version;
//!   we only *read* `runtime.dir` / `runtime.avdDir` from it so an existing
//!   install's runtime and Android data are reused as-is.
//! - `%APPDATA%\windroid\rust-settings.json` — this Rust version's own
//!   settings, so the two builds never fight over one file.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Resolution presets: (width, height, density dpi).
/// Density scales with resolution at a constant 360dp logical width,
/// mirroring the Electron build (v0.6.16) so text stays readable.
pub const RESOLUTIONS: [(u32, u32, u32); 6] = [
    (540, 960, 240),
    (720, 1280, 320),
    (900, 1600, 400),
    (1080, 1920, 480),
    (1080, 2400, 480),
    (1440, 2560, 640),
];

/// GPU backends offered in settings, in fallback order.
pub const GPU_MODES: [&str; 4] = ["host", "angle_indirect", "swangle", "software"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    /// Index into RESOLUTIONS.
    pub resolution: usize,
    /// One of GPU_MODES.
    pub gpu: String,
    /// Apply maximum Android font scale (1.30) after boot.
    pub max_font: bool,
    pub memory_mb: u32,
    pub cores: u32,
    pub data_mb: u32,
    /// Theme auto-switch by local time (07:00-19:00 暖阳， else 深夜）.
    #[serde(default = "default_true")]
    pub theme_auto: bool,
    /// Manual theme choice when auto is off: false = 暖阳， true = 深夜.
    #[serde(default)]
    pub theme_dark: bool,
    /// Escape hatch: minimize the emulator window on boot; clicking
    /// an app / the desktop tile restores it.
    #[serde(default)]
    pub emu_minimized: bool,
    /// First-run onboarding completed (returning users skip it).
    #[serde(default)]
    pub onboarding_done: bool,
    /// UI language chosen in onboarding step 1 (default English).
    #[serde(default = "default_language")]
    pub language: String,
    /// Onboarding options, saved and applied.
    #[serde(default = "default_true")]
    pub play_store: bool,
    #[serde(default)]
    pub magisk: bool,
    #[serde(default = "default_true")]
    pub install_lawnchair: bool,
    /// Lawnchair auto-install already done once.
    #[serde(default)]
    pub lawnchair_done: bool,
}

fn default_language() -> String {
    "en".to_string()
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            resolution: 3, // 1080x1920
            gpu: "host".to_string(),
            max_font: true,
            memory_mb: 4096,
            cores: 4,
            data_mb: 6144,
            theme_auto: true,
            theme_dark: false,
            emu_minimized: false,
            onboarding_done: false,
            language: default_language(),
            play_store: true,
            magisk: false,
            install_lawnchair: true,
            lawnchair_done: false,
        }
    }
}

impl Settings {
    pub fn screen(&self) -> (u32, u32, u32) {
        RESOLUTIONS[self.resolution.min(RESOLUTIONS.len() - 1)]
    }

    pub fn load() -> Self {
        let path = data_dir().join("rust-settings.json");
        let mut s: Settings = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if !GPU_MODES.contains(&s.gpu.as_str()) {
            s.gpu = "host".to_string();
        }
        if s.resolution >= RESOLUTIONS.len() {
            s.resolution = 3;
        }
        s.memory_mb = s.memory_mb.clamp(1024, 16384);
        s.cores = s.cores.clamp(1, 16);
        s.data_mb = s.data_mb.clamp(2048, 65536);
        s
    }

    pub fn save(&self) {
        let dir = data_dir();
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(dir.join("rust-settings.json"), text);
        }
    }
}

/// `%APPDATA%\windroid` — shared with the Electron build (AVD, settings).
pub fn data_dir() -> PathBuf {
    if let Ok(appdata) = std::env::var("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("windroid");
        }
    }
    // Non-Windows fallback (dev / tests only).
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(home).join(".windroid")
}

/// Read `runtime.dir` / `runtime.avdDir` from the Electron settings.json.
/// Returns (runtime_dir, avd_dir), each empty when unset.
pub fn electron_runtime_dirs() -> (String, String) {
    let path = data_dir().join("settings.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return (String::new(), String::new());
    };
    let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else {
        return (String::new(), String::new());
    };
    let get = |key: &str| {
        v.get("runtime")
            .and_then(|r| r.get(key))
            .and_then(|d| d.as_str())
            .unwrap_or("")
            .trim()
            .to_string()
    };
    (get("dir"), get("avdDir"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_sane() {
        let s = Settings::default();
        assert_eq!(s.screen(), (1080, 1920, 480));
        assert!(GPU_MODES.contains(&s.gpu.as_str()));
        assert!(s.max_font);
        assert!(!s.emu_minimized);
    }
}
