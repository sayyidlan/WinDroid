#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! WinDroid — Windows Subsystem for Android.
//!
//! Native egui app, no Electron, no webview. Standalone layout:
//! WinDroid.exe + runtime.zip (or a `runtime\` folder) in one folder;
//! first launch unpacks and expands the runtime next to the exe.
//! An existing Electron install's runtime/data are still reused as a
//! fallback, so installed apps carry over.
//!
//! UI: left sidebar （应用/安装 APK/设置/使用手册）, app tile grid,
//! status pill, bottom hint bar. Two themes — 暖阳 (warm light) and
//! 深夜 (warm dark) — auto-switching by local time by default.
//!
//! v1 scope: runtime discovery + same-folder deploy, start/stop with
//! GPU fallback, app list, launch apps, install APKs (picker +
//! drag-and-drop), desktop entry, settings, kill-all-on-exit. The
//! emulator's own window is the Android screen; per-app window
//! embedding is TODO (see README).

mod adb;
mod download;
mod apkicon;
mod emulator;
mod procutil;
mod i18n;
mod rtl;
mod runtime;
mod settings;
mod userdata;
mod winfix;

use adb::{Adb, AppInfo};
use emulator::RunningEmulator;
use runtime::Runtime;
use settings::{Settings, GPU_MODES, RESOLUTIONS};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

// ---------- Themes ----------

#[derive(PartialEq, Clone, Copy, Debug)]
enum ThemeKind {
    /// 暖阳 — warm cream light theme (daytime).
    Warm,
    /// 深夜 — warm dark theme (night).
    Dark,
}

/// Design tokens following the CDS (Claude desktop design system)
/// token layer, as documented by the MIT-licensed open-claude-ui
/// project (code-examples/cds-theme.css): 4-layer surface ladder,
/// alpha hairlines (black/white 5/10/20%), clay #d97757 with brand
/// fill #c6613f, radius matrix (button 8, panel 10, card 12,
/// dialog 16, pill 999), motion 60/120/200ms. Values copied, no
/// code vendored. UI labels stay 暖阳 / 深夜.
#[derive(Clone, Copy)]
struct Palette {
    /// Surface 0 — sidebar / canvas base.
    surface0: egui::Color32,
    /// Surface 1 — main page background.
    surface1: egui::Color32,
    /// Surface 2 — cards.
    surface2: egui::Color32,
    /// Surface 3 — elevated / inputs / popovers.
    surface3: egui::Color32,
    /// Alpha-1 ghost hover fill (5%).
    hover: egui::Color32,
    /// Alpha-2 selected fill (10%).
    selected: egui::Color32,
    /// Alpha-2 hairline border (10%).
    border: egui::Color32,
    /// Alpha-3 strong border (20%).
    border_strong: egui::Color32,
    text: egui::Color32,
    secondary: egui::Color32,
    muted: egui::Color32,
    /// Clay accent #d97757 (dots, focus, highlights).
    accent: egui::Color32,
    /// Brand fill #c6613f (primary brand button).
    accent_fill: egui::Color32,
    /// Brand fill hover #d97757 light / #e08264 dark.
    accent_hover: egui::Color32,
    seg_track: egui::Color32,
    seg_thumb: egui::Color32,
    /// Input-like controls (dropdowns, value fields, search):
    /// white card surface in 暖阳， CDS dark surface in 深夜.
    /// Never a gray slab — egui's default weak_bg_fill (gray 230)
    /// is what made 0.7.3 settings controls look like concrete.
    control: egui::Color32,
    /// Control hover: fill deepens a touch, border goes strong.
    control_hover: egui::Color32,
    red: egui::Color32,
    shadow_alpha: u8,
    dark: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> egui::Color32 {
    egui::Color32::from_rgb(r, g, b)
}

const fn rgba(r: u8, g: u8, b: u8, a: u8) -> egui::Color32 {
    // Color32 stores premultiplied alpha; from_rgba_unmultiplied is
    // not const, so premultiply here.
    egui::Color32::from_rgba_premultiplied(
        ((r as u16 * a as u16) / 255) as u8,
        ((g as u16 * a as u16) / 255) as u8,
        ((b as u16 * a as u16) / 255) as u8,
        a,
    )
}

/// 暖阳 = CDS light ladder:
/// surface0 #f9f9f7, surface1 #fcfcfb, surface2/3 #ffffff,
/// text #0b0b0b / secondary #52514e / muted #898781,
/// hairlines black 5/10/20%, segmented track black 6% thumb white.
const WARM: Palette = Palette {
    surface0: rgb(0xF9, 0xF9, 0xF7),
    surface1: rgb(0xFC, 0xFC, 0xFB),
    surface2: rgb(0xFF, 0xFF, 0xFF),
    surface3: rgb(0xFF, 0xFF, 0xFF),
    hover: rgba(0x0B, 0x0B, 0x0B, 13),
    selected: rgba(0x0B, 0x0B, 0x0B, 26),
    border: rgba(0x0B, 0x0B, 0x0B, 26),
    border_strong: rgba(0x0B, 0x0B, 0x0B, 51),
    text: rgb(0x0B, 0x0B, 0x0B),
    secondary: rgb(0x52, 0x51, 0x4E),
    muted: rgb(0x89, 0x87, 0x81),
    accent: rgb(0xD9, 0x77, 0x57),
    accent_fill: rgb(0xC6, 0x61, 0x3F),
    accent_hover: rgb(0xD9, 0x77, 0x57),
    seg_track: rgba(0, 0, 0, 15),
    seg_thumb: rgb(0xFF, 0xFF, 0xFF),
    control: rgb(0xFF, 0xFF, 0xFF),
    control_hover: rgb(0xF5, 0xF5, 0xF3),
    red: rgb(0xEF, 0x44, 0x44),
    shadow_alpha: 20,
    dark: false,
};

/// 深夜 = CDS dark ladder (much darker than a warm-gray theme):
/// surface0 #0b0b0b, surface1 #151515, surface2 #1a1a19,
/// surface3 #20201f, text #f0efec / secondary #c3c2b7 / muted
/// #898781, hairlines white 5/10/20%, segmented track white 8%
/// thumb #2c2c2a, clay hover #e08264.
const DARK: Palette = Palette {
    surface0: rgb(0x0B, 0x0B, 0x0B),
    surface1: rgb(0x15, 0x15, 0x15),
    surface2: rgb(0x1A, 0x1A, 0x19),
    surface3: rgb(0x20, 0x20, 0x1F),
    hover: rgba(0xFF, 0xFF, 0xFF, 13),
    selected: rgba(0xFF, 0xFF, 0xFF, 26),
    border: rgba(0xFF, 0xFF, 0xFF, 26),
    border_strong: rgba(0xFF, 0xFF, 0xFF, 51),
    text: rgb(0xF0, 0xEF, 0xEC),
    secondary: rgb(0xC3, 0xC2, 0xB7),
    muted: rgb(0x89, 0x87, 0x81),
    accent: rgb(0xD9, 0x77, 0x57),
    accent_fill: rgb(0xC6, 0x61, 0x3F),
    accent_hover: rgb(0xE0, 0x82, 0x64),
    seg_track: rgba(0xFF, 0xFF, 0xFF, 20),
    seg_thumb: rgb(0x2C, 0x2C, 0x2A),
    control: rgb(0x20, 0x20, 0x1F),
    control_hover: rgb(0x2A, 0x2A, 0x28),
    red: rgb(0xEF, 0x44, 0x44),
    shadow_alpha: 90,
    dark: true,
};

impl ThemeKind {
    fn palette(&self) -> Palette {
        match self {
            ThemeKind::Warm => WARM,
            ThemeKind::Dark => DARK,
        }
    }
}

/// Auto: 07:00-19:00 暖阳， otherwise 深夜 (same rule as his website).
fn theme_kind(auto: bool, manual_dark: bool, hour: u32) -> ThemeKind {
    if auto {
        if (7..19).contains(&hour) {
            ThemeKind::Warm
        } else {
            ThemeKind::Dark
        }
    } else if manual_dark {
        ThemeKind::Dark
    } else {
        ThemeKind::Warm
    }
}

fn lerp_color(a: egui::Color32, b: egui::Color32, t: f32) -> egui::Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    egui::Color32::from_rgba_unmultiplied(
        mix(a.r(), b.r()),
        mix(a.g(), b.g()),
        mix(a.b(), b.b()),
        mix(a.a(), b.a()),
    )
}

fn serif(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("serif".into()))
}

// ---------- App state ----------

#[derive(PartialEq, Clone, Copy)]
enum Status {
    NoRuntime,
    Deploying,
    Stopped,
    Starting,
    Ready,
    Stopping,
}

impl Status {
    fn label(&self, pal: &Palette) -> (&'static str, egui::Color32) {
        // CDS status dot: clay for ready/running, red for error.
        match self {
            Status::NoRuntime => ("需要部署", pal.red),
            Status::Deploying => ("部署运行时中…", pal.accent),
            Status::Stopped => ("未启动", pal.muted),
            Status::Starting => ("启动中…", pal.accent),
            Status::Ready => ("运行时已就绪", pal.accent),
            Status::Stopping => ("停止中…", pal.accent),
        }
    }

    fn hint(&self) -> &'static str {
        match self {
            Status::NoRuntime => "还没找到运行时 —— 把 runtime.zip 放到 WinDroid.exe 同一层",
            Status::Deploying => "正在部署运行时，第一次需要几分钟，进度看日志",
            Status::Stopped => "运行时未启动 —— 点「启动安卓」，或打开任意应用自动开机",
            Status::Starting => "安卓启动中，稍等一下…",
            Status::Ready => "运行时已就绪 —— 点应用图标打开，或把 APK 拖进来安装",
            Status::Stopping => "正在停止并清理进程…",
        }
    }
}

#[derive(PartialEq, Clone, Copy)]
enum Page {
    Apps,
    Install,
    Settings,
    Manual,
}

enum Msg {
    Log(String),
    Deployed(Result<Runtime, String>),
    Started(Result<RunningEmulator, String>),
    Stopped,
    Apps(Result<(Vec<AppInfo>, Option<AppInfo>), String>),
    /// Real icon extracted/cached for a package.
    Icon(String, PathBuf),
    Action(Result<String, String>),
    /// Lawnchair pre-download progress percent (onboarding UI).
    LawnchairProgress(u8),
    LawnchairDownloaded(Result<PathBuf, String>),
    /// First-boot Lawnchair install + set-default finished; only
    /// now may Android be presented as ready.
    LawnchairReady,
    Cleaned,
}

#[derive(Clone)]
enum Pending {
    Desktop,
    Launch(String),
    Install(PathBuf),
}

struct App {
    /// Stored so background threads can wake the UI after sending a
    /// Msg. Without request_repaint, egui sleeps once Ready and
    /// results (app list!) sit in the channel until the user happens
    /// to click the window — which is behind the emulator window.
    ctx: egui::Context,
    settings: Settings,
    runtime: Option<Runtime>,
    status: Status,
    running: Option<RunningEmulator>,
    apps: Vec<AppInfo>,
    /// Default launcher (Lawnchair / Pixel Launcher…), pinned first.
    home_app: Option<AppInfo>,
    /// Real app icons by package, loaded as textures.
    icons: std::collections::HashMap<String, egui::TextureHandle>,
    search: String,
    log: Vec<String>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    pending: Option<Pending>,
    busy_action: bool,
    cleaning: bool,
    /// Set when the window is closed mid-boot so the start thread stops
    /// instead of retrying GPU backends behind a closing window.
    cancel_start: Arc<AtomicBool>,
    logo: Option<egui::TextureHandle>,
    page: Page,
    show_log: bool,
    theme: ThemeKind,
    last_theme_check: std::time::Instant,
    last_topmost_sweep: std::time::Instant,
    /// Candidate windows already logged this boot (dedup by desc).
    emu_seen_logged: Vec<String>,
    emu_missing_logged: bool,
    /// Minimized-start escape hatch already applied this boot.
    emu_minimized_done: bool,
    /// Theme the DWM window border was last set for.
    dwm_theme: Option<ThemeKind>,
    ready_at: Option<std::time::Instant>,
    show_settings: bool,
    /// Onboarding step 0..=4 (language/welcome/runtime/options/done).
    ob_step: usize,
    /// Lawnchair pre-download state for onboarding progress UI.
    lawnchair_progress: Option<u8>,
    lawnchair_downloading: bool,
    settings_section: usize,
    settings_search: String,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        install_fonts(&cc.egui_ctx);
        let settings = Settings::load();
        let theme = theme_kind(settings.theme_auto, settings.theme_dark, winfix::local_hour());
        apply_theme(&cc.egui_ctx, theme);
        let (tx, rx) = channel();
        let mut app = Self {
            ctx: cc.egui_ctx.clone(),
            settings,
            runtime: None,
            status: Status::NoRuntime,
            running: None,
            apps: Vec::new(),
            home_app: None,
            icons: std::collections::HashMap::new(),
            search: String::new(),
            log: Vec::new(),
            tx,
            rx,
            pending: None,
            busy_action: false,
            cleaning: false,
            cancel_start: Arc::new(AtomicBool::new(false)),
            logo: load_logo(&cc.egui_ctx),
            page: Page::Apps,
            show_log: true,
            theme,
            last_theme_check: std::time::Instant::now(),
            last_topmost_sweep: std::time::Instant::now(),
            emu_seen_logged: Vec::new(),
            emu_missing_logged: false,
            emu_minimized_done: false,
            dwm_theme: None,
            ready_at: None,
            show_settings: false,
            ob_step: 0,
            lawnchair_progress: None,
            lawnchair_downloading: false,
            settings_section: 0,
            settings_search: String::new(),
        };
        // Returning users (settings file already existed and a
        // runtime is discoverable) skip onboarding entirely.
        if !app.settings.onboarding_done
            && crate::settings::data_dir()
                .join("rust-settings.json")
                .is_file()
            && runtime::discover().is_some()
        {
            app.settings.onboarding_done = true;
            app.settings.save();
        }
        // Same-folder deployment (runtime.zip / compressed images)
        // comes first; otherwise discover an existing runtime.
        if runtime::needs_deploy() {
            app.start_deploy();
        } else {
            app.runtime = runtime::discover();
            match &app.runtime {
                Some(rt) => {
                    app.status = Status::Stopped;
                    app.push_log(format!(
                        "运行时：{}（镜像 android-{}/{}）",
                        rt.root.display(),
                        rt.image.api,
                        rt.image.tag
                    ));
                }
                None => app.push_log(
                    "没找到安卓运行时：把 runtime.zip 或 runtime 文件夹放到 \
                     WinDroid.exe 同一层，重启或点「重新检测」即可"
                        .to_string(),
                ),
            }
        }
        // Lawnchair first, boot second: if the user opted in and
        // first-boot install hasn't happened, fetch the APK now —
        // silently, in the background — so boot never waits on a
        // download and never lands on Pixel Launcher first.
        if app.settings.onboarding_done {
            app.start_lawnchair_download();
        }
        app
    }

    /// Silently pre-download the Lawnchair APK (native HTTP, no
    /// console window) with progress for the onboarding UI.
    fn start_lawnchair_download(&mut self) {
        if !self.settings.install_lawnchair
            || self.settings.lawnchair_done
            || self.lawnchair_downloading
        {
            return;
        }
        if adb::lawnchair_apk_path().is_file() {
            self.lawnchair_progress = Some(100);
            return;
        }
        self.lawnchair_downloading = true;
        self.lawnchair_progress = Some(0);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let ptx = tx.clone();
            let pctx = ctx.clone();
            let result = adb::download_lawnchair(&move |pct| {
                let _ = ptx.send(Msg::LawnchairProgress(pct));
                pctx.request_repaint();
            });
            let _ = tx.send(Msg::LawnchairDownloaded(result));
            ctx.request_repaint();
        });
    }

    fn pal(&self) -> Palette {
        self.theme.palette()
    }

    fn push_log(&mut self, line: String) {
        self.log.push(line);
        if self.log.len() > 300 {
            self.log.drain(..self.log.len() - 300);
        }
    }

    /// Unpack/expand the same-folder runtime on a background thread.
    fn start_deploy(&mut self) {
        self.status = Status::Deploying;
        self.push_log("检测到同目录运行时包，开始部署…".to_string());
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let log_tx = tx.clone();
            let log_ctx = ctx.clone();
            let log = move |line: String| {
                let _ = log_tx.send(Msg::Log(line));
                log_ctx.request_repaint();
            };
            let result = runtime::deploy_same_folder(&log);
            let _ = tx.send(Msg::Deployed(result));
            ctx.request_repaint();
        });
    }

    /// 重新检测 button: deploy if work is waiting, else discover.
    fn redetect(&mut self) {
        if self.status == Status::Deploying {
            return;
        }
        if runtime::needs_deploy() {
            self.start_deploy();
            return;
        }
        self.runtime = runtime::discover();
        match &self.runtime {
            Some(rt) => {
                self.status = Status::Stopped;
                self.push_log(format!("找到运行时：{}", rt.root.display()));
            }
            None => {
                self.status = Status::NoRuntime;
                self.push_log(
                    "还是没找到运行时：把 runtime.zip 放到 WinDroid.exe 同一层再试"
                        .to_string(),
                );
            }
        }
    }

    fn start_runtime(&mut self, pending: Option<Pending>) {
        let Some(rt) = self.runtime.clone() else {
            return;
        };
        if self.status == Status::Starting || self.status == Status::Ready {
            if let Some(p) = pending {
                self.run_pending(p);
            }
            return;
        }
        if self.status != Status::Stopped {
            return;
        }
        self.pending = pending;
        self.status = Status::Starting;
        self.emu_seen_logged.clear();
        self.emu_missing_logged = false;
        self.emu_minimized_done = false;
        self.cancel_start.store(false, Ordering::SeqCst);
        let settings = self.settings.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let cancel = self.cancel_start.clone();
        std::thread::spawn(move || {
            let log_tx = tx.clone();
            let log_ctx = ctx.clone();
            let log = move |line: String| {
                let _ = log_tx.send(Msg::Log(line));
                log_ctx.request_repaint();
            };
            let result = emulator::start(&rt, &settings, &log, &cancel);
            let _ = tx.send(Msg::Started(result));
            ctx.request_repaint();
        });
    }

    fn stop_runtime(&mut self) {
        let (Some(rt), Some(mut running)) = (self.runtime.clone(), self.running.take()) else {
            return;
        };
        self.status = Status::Stopping;
        self.apps.clear();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            emulator::stop(&rt, &mut running);
            let _ = tx.send(Msg::Stopped);
            ctx.request_repaint();
        });
    }

    fn load_icon(&mut self, ctx: &egui::Context, package: &str, path: &PathBuf) {
        if self.icons.contains_key(package) {
            return;
        }
        let Ok(img) = image::open(path) else { return };
        let rgba = img.to_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        let tex = ctx.load_texture(
            format!("app-icon-{package}"),
            color,
            egui::TextureOptions::LINEAR,
        );
        self.icons.insert(package.to_string(), tex);
    }

    fn refresh_apps(&mut self) {
        let Some(rt) = self.runtime.clone() else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let adb = Adb::new(&rt);
            // Lawnchair is the chosen launcher: if installed but not
            // the default home (data reset can revert to Pixel),
            // make it default so the pinned tile is Lawnchair.
            adb.ensure_lawnchair_home(&|line| {
                let _ = tx.send(Msg::Log(line));
                ctx.request_repaint();
            });
            // Retry: right after boot the package service may lag
            // behind sys.boot_completed, and an empty/error result
            // there must not stick as "no apps".
            let result = adb.list_apps_retry();
            let packages: Vec<String> = match &result {
                Ok((apps, home)) => apps
                    .iter()
                    .map(|a| a.package.clone())
                    .chain(home.iter().map(|h| h.package.clone()))
                    .collect(),
                Err(_) => Vec::new(),
            };
            let _ = tx.send(Msg::Apps(result));
            ctx.request_repaint();
            // Real icons, extracted one by one in the background
            // (cached after first time); tiles upgrade from the
            // letter placeholder as each icon lands.
            let mut icon_logged = 0;
            for package in packages {
                match adb.extract_icon(&package) {
                    Ok(path) => {
                        if icon_logged < 3 {
                            icon_logged += 1;
                            let _ = tx.send(Msg::Log(format!(
                                "应用图标已提取：{package}"
                            )));
                        }
                        let _ = tx.send(Msg::Icon(package, path));
                    }
                    Err(reason) => {
                        if icon_logged < 5 {
                            icon_logged += 1;
                            let _ = tx.send(Msg::Log(format!(
                                "应用图标提取失败：{package}（{reason}）"
                            )));
                        }
                    }
                }
                ctx.request_repaint();
            }
        });
    }

    fn run_pending(&mut self, pending: Pending) {
        let Some(rt) = self.runtime.clone() else {
            return;
        };
        // Clicking an app / the Lawnchair tile means the user wants
        // to SEE Android: bring the emulator window to the
        // foreground normally (undoing minimized-start / manual
        // minimize). That's desired behavior, not a fight.
        if matches!(pending, Pending::Desktop | Pending::Launch(_)) {
            winfix::restore_emulator_window();
        }
        self.busy_action = true;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let adb = Adb::new(&rt);
            let result = match pending {
                Pending::Desktop => adb
                    .open_desktop()
                    .map(|_| "已打开安卓桌面（看模拟器窗口）".to_string()),
                Pending::Launch(pkg) => adb
                    .start_app(&pkg)
                    .map(|c| format!("已启动 {c}（看模拟器窗口）")),
                Pending::Install(path) => {
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    adb.install_apk(&path)
                        .map(|_| format!("安装成功：{name}"))
                        .map_err(|e| format!("安装失败 {name}：{e}"))
                }
            };
            let _ = tx.send(Msg::Action(result));
            ctx.request_repaint();
        });
    }

    fn ensure_ready_then(&mut self, pending: Pending) {
        if self.status == Status::Ready {
            self.run_pending(pending);
        } else if self.status == Status::Stopped {
            self.start_runtime(Some(pending));
        } else if self.status == Status::Starting {
            self.pending = Some(pending);
        }
    }

    /// Present Android as ready: status, max-font, acore fix,
    /// app list, pending action. Split out of the Started handler
    /// so first boot can gate this on Lawnchair being installed
    /// and set as default home first.
    fn present_ready(&mut self, ctx: &egui::Context) {
        self.status = Status::Ready;
        self.ready_at = Some(std::time::Instant::now());
        // Max-font applies on every boot, like the Electron build.
        if let Some(rt) = self.runtime.clone() {
            let max = self.settings.max_font;
            std::thread::spawn(move || {
                let _ = Adb::new(&rt).set_font_scale(max);
            });
        }
        // One-shot acore crash-loop auto-fix per boot.
        if let Some(rt) = self.runtime.clone() {
            let tx = self.tx.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let log = |line: String| {
                    let _ = tx.send(Msg::Log(line));
                    ctx2.request_repaint();
                };
                Adb::new(&rt).fix_acore_crash_loop(&log);
            });
        }
        let _ = ctx;
        self.refresh_apps();
        if let Some(p) = self.pending.take() {
            self.run_pending(p);
        }
    }

    fn handle_messages(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Log(line) => self.push_log(line),
                Msg::Deployed(Ok(rt)) => {
                    self.push_log(format!("运行时就绪：{}", rt.root.display()));
                    self.runtime = Some(rt);
                    self.status = Status::Stopped;
                }
                Msg::Deployed(Err(e)) => {
                    self.status = Status::NoRuntime;
                    self.push_log(format!("部署运行时失败：{e}"));
                }
                Msg::Started(Ok(mut running)) if self.cleaning => {
                    // Window was closed while booting and the emulator
                    // still came up: stop it, then let the close through.
                    self.pending = None;
                    self.status = Status::Stopping;
                    if let Some(rt) = self.runtime.clone() {
                        let tx = self.tx.clone();
                        let ctx2 = ctx.clone();
                        std::thread::spawn(move || {
                            emulator::stop(&rt, &mut running);
                            let _ = tx.send(Msg::Cleaned);
                            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                            ctx2.request_repaint();
                        });
                    } else {
                        self.cleaning = false;
                        self.status = Status::Stopped;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Msg::Started(Ok(running)) => {
                    self.push_log(format!("渲染后端：{}", running.gpu));
                    self.running = Some(running);
                    // Lawnchair first, then boot is presented: if the
                    // user opted in and first-boot setup hasn't run,
                    // install Lawnchair + set it as default home
                    // BEFORE marking Ready / listing apps, so the
                    // user never lands on Pixel Launcher first. The
                    // APK was pre-downloaded during onboarding (or
                    // at startup); failure logs and boot continues.
                    if self.settings.install_lawnchair
                        && !self.settings.lawnchair_done
                    {
                        self.push_log(
                            "安卓已启动，正在把 Lawnchair 装好并设为默认桌面…"
                                .to_string(),
                        );
                        if let Some(rt) = self.runtime.clone() {
                            let tx = self.tx.clone();
                            let ctx2 = ctx.clone();
                            std::thread::spawn(move || {
                                let log = |line: String| {
                                    let _ = tx.send(Msg::Log(line));
                                    ctx2.request_repaint();
                                };
                                Adb::new(&rt).prepare_lawnchair_home(&log);
                                let _ = tx.send(Msg::LawnchairReady);
                                ctx2.request_repaint();
                            });
                        } else {
                            self.present_ready(ctx);
                        }
                    } else {
                        self.present_ready(ctx);
                    }
                }
                Msg::Started(Err(e)) => {
                    self.status = Status::Stopped;
                    self.pending = None;
                    self.push_log(e);
                    if self.cleaning {
                        // Closed mid-boot and the start thread is done:
                        // nothing of ours is left running, close for real.
                        self.cleaning = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Msg::Stopped => {
                    self.status = Status::Stopped;
                    self.push_log("模拟器已停止，相关进程已清理".to_string());
                    if self.cleaning {
                        self.cleaning = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                Msg::Apps(Ok((apps, home))) => {
                    self.push_log(format!(
                        "共 {} 个应用（含系统应用）",
                        apps.len() + usize::from(home.is_some())
                    ));
                    if let Some(home) = &home {
                        self.push_log(format!("默认桌面应用：{}", home.label));
                    }
                    self.apps = apps;
                    self.home_app = home;
                    // Cached icons load immediately; the rest stream
                    // in via Msg::Icon from the extraction thread.
                    let packages: Vec<String> = self
                        .apps
                        .iter()
                        .map(|a| a.package.clone())
                        .chain(self.home_app.iter().map(|h| h.package.clone()))
                        .collect();
                    for package in packages {
                        if let Some(path) = Adb::cached_icon(&package) {
                            self.load_icon(ctx, &package, &path);
                        }
                    }
                }
                Msg::Icon(package, path) => {
                    self.load_icon(ctx, &package, &path);
                }
                Msg::Apps(Err(e)) => self.push_log(format!("读应用列表失败：{e}")),
                Msg::LawnchairProgress(pct) => {
                    self.lawnchair_progress = Some(pct);
                }
                Msg::LawnchairDownloaded(Ok(_)) => {
                    self.lawnchair_downloading = false;
                    self.lawnchair_progress = Some(100);
                    self.push_log(
                        "Lawnchair 已下载好，开机时自动安装并设为默认桌面"
                            .to_string(),
                    );
                }
                Msg::LawnchairDownloaded(Err(e)) => {
                    self.lawnchair_downloading = false;
                    self.lawnchair_progress = None;
                    self.push_log(format!(
                        "Lawnchair 下载失败（{e}），开机时会自动重试"
                    ));
                }
                Msg::LawnchairReady => {
                    self.settings.lawnchair_done = true;
                    self.settings.save();
                    // Closed/stopped while Lawnchair was installing:
                    // don't resurrect Ready over a stopping runtime.
                    if !self.cleaning && self.running.is_some() {
                        self.present_ready(ctx);
                    }
                }
                Msg::Action(Ok(line)) => {
                    self.busy_action = false;
                    let was_install = line.starts_with("安装成功");
                    self.push_log(line);
                    if was_install {
                        self.refresh_apps();
                    }
                }
                Msg::Action(Err(e)) => {
                    self.busy_action = false;
                    self.push_log(e);
                }
                Msg::Cleaned => {
                    self.cleaning = false;
                    self.status = Status::Stopped;
                }
            }
        }
    }

    /// Kill emulator/qemu/our adb before the window really closes.
    /// Deploying is allowed to close: a partial unpack/expand is
    /// detected and redone on next launch.
    fn handle_close(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.viewport().close_requested()) {
            return;
        }
        if self.cleaning {
            // Cleanup is under way (stop thread, or waiting on a start/
            // stop thread to report back). Only let the re-issued Close
            // through once nothing is in flight.
            if self.running.is_none()
                && self.status != Status::Starting
                && self.status != Status::Stopping
            {
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        if matches!(self.status, Status::Starting | Status::Stopping) {
            // A start/stop thread owns the emulator right now, so there
            // is no handle to kill here. Cancel the boot, hold the
            // window open, and let handle_messages close it once the
            // thread reports back — otherwise qemu is orphaned.
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.cleaning = true;
            self.cancel_start.store(true, Ordering::SeqCst);
            self.push_log("正在清理模拟器进程，清理完自动关闭…".to_string());
            return;
        }
        if self.running.is_none() {
            return; // nothing to clean, let it close
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        self.cleaning = true;
        self.status = Status::Stopping;
        if let (Some(rt), Some(mut running)) = (self.runtime.clone(), self.running.take()) {
            let tx = self.tx.clone();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                emulator::stop(&rt, &mut running);
                let _ = tx.send(Msg::Cleaned);
                ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
                ctx2.request_repaint();
            });
        }
    }

    /// Re-evaluate the theme (auto by clock, checked every minute).
    fn refresh_theme(&mut self, ctx: &egui::Context, force: bool) {
        if !force && self.last_theme_check.elapsed() < std::time::Duration::from_secs(60) {
            return;
        }
        self.last_theme_check = std::time::Instant::now();
        let kind = theme_kind(
            self.settings.theme_auto,
            self.settings.theme_dark,
            winfix::local_hour(),
        );
        if kind != self.theme {
            self.theme = kind;
            apply_theme(ctx, kind);
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // eframe's default clear color is near-black; on a frameless
        // window that shows as a black frame around the edge.
        self.theme.palette().surface0.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_messages(ctx);
        self.handle_close(ctx);
        self.refresh_theme(ctx, false);
        // DWM border/caption color follows the theme, so the
        // frameless window has no hard black outline on Win11.
        if self.dwm_theme != Some(self.theme) {
            let pal = self.theme.palette();
            winfix::set_main_window_border(
                pal.surface0.r(),
                pal.surface0.g(),
                pal.surface0.b(),
                pal.dark,
            );
            self.dwm_theme = Some(self.theme);
        }
        if matches!(
            self.status,
            Status::Starting | Status::Stopping | Status::Deploying
        ) || self.busy_action
            || self.status == Status::Ready
        {
            // 300ms heartbeat while the emulator exists: drives the
            // window sweep (the emulator re-asserts topmost/focus
            // faster than the old 1s sweep could catch) and the
            // status-dot breathing.
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        } else {
            // Idle heartbeat so the theme still flips on the hour.
            ctx.request_repaint_after(std::time::Duration::from_secs(30));
        }
        // Emulator window manners: the Android screen stays visible
        // like any normal window. The sweep only clears WS_EX_TOPMOST
        // whenever set and clamps the window fully into the work
        // area if partly off-screen (plus the optional
        // minimized-start). No z-order enforcement, no pushing it
        // behind WinDroid — that overshot (0.7.4).
        if matches!(self.status, Status::Starting | Status::Ready)
            && self.last_topmost_sweep.elapsed() >= std::time::Duration::from_millis(300)
        {
            self.last_topmost_sweep = std::time::Instant::now();
            let minimize = self.settings.emu_minimized && !self.emu_minimized_done;
            let report = winfix::sweep_emulator_windows(
                self.runtime.as_ref().map(|rt| rt.root.as_path()),
                minimize,
            );
            for seen in &report.seen {
                if !self.emu_seen_logged.contains(seen) {
                    self.emu_seen_logged.push(seen.clone());
                    self.push_log(format!("发现模拟器窗口：{seen}"));
                }
            }
            for action in &report.actions {
                // Timestamped so action frequency is visible.
                self.push_log(format!("[{}] {action}", winfix::local_clock()));
            }
            if report.minimized {
                self.emu_minimized_done = true;
            }
            // Diagnostic: booted a while ago but sweep never saw the
            // window — that tells us matching itself is failing.
            if self.status == Status::Ready
                && self.emu_seen_logged.is_empty()
                && !self.emu_missing_logged
                && self
                    .ready_at
                    .map(|t| t.elapsed() > std::time::Duration::from_secs(5))
                    .unwrap_or(false)
            {
                self.emu_missing_logged = true;
                self.push_log(
                    "警告：窗口巡检没发现模拟器窗口（标题和进程名都没匹配上）"
                        .to_string(),
                );
            }
        }

        // Drag-and-drop APK install (works on every page).
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| {
                    p.extension()
                        .map(|e| e.eq_ignore_ascii_case("apk"))
                        .unwrap_or(false)
                })
                .collect()
        });
        for apk in dropped {
            self.push_log(format!("拖入 APK：{}", apk.display()));
            self.ensure_ready_then(Pending::Install(apk));
        }
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        let pal = self.pal();

        egui::TopBottomPanel::top("title-bar")
            .exact_height(40.0)
            .frame(egui::Frame::new().fill(pal.surface0))
            .show(ctx, |ui| self.title_bar_ui(ui));

        if !self.settings.onboarding_done {
            egui::CentralPanel::default()
                .frame(egui::Frame::new().fill(pal.surface1))
                .show(ctx, |_ui| {});
            self.onboarding_ui(ctx);
            resize_edges(ctx);
            return;
        }

        // Panel frames carry NO stroke: a stroked panel frame draws
        // a rectangle around the whole window edge (the black frame
        // Sayyid saw). Dividers are single hairlines drawn inside
        // the panel UIs instead.
        egui::SidePanel::left("sidebar")
            .exact_width(224.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(pal.surface0))
            .show(ctx, |ui| self.sidebar_ui(ui));

        egui::TopBottomPanel::bottom("hint-bar")
            .frame(
                egui::Frame::new()
                    .fill(pal.surface0)
                    .inner_margin(egui::Margin::symmetric(18, 7)),
            )
            .show(ctx, |ui| self.hint_bar_ui(ui));

        if self.show_log {
            egui::TopBottomPanel::bottom("log-panel")
                .frame(
                    egui::Frame::new()
                        .fill(pal.surface1)
                        .inner_margin(egui::Margin::symmetric(18, 8)),
                )
                .show(ctx, |ui| self.log_ui(ui));
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(pal.surface1))
            .show(ctx, |ui| {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(32, 26))
                    .show(ui, |ui| match self.page {
                        Page::Apps => self.apps_page(ui),
                        Page::Install => self.install_page(ui),
                        Page::Settings => self.apps_page(ui),
                        Page::Manual => self.manual_page(ui),
                    });
            });

        if hovering {
            egui::Area::new(egui::Id::new("drop-overlay"))
                .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(pal.surface3)
                        .stroke(egui::Stroke::new(1.0_f32, pal.accent))
                        .corner_radius(20)
                        .shadow(egui::epaint::Shadow {
                            offset: [0, 8],
                            blur: 24,
                            spread: 0,
                            color: egui::Color32::from_rgba_unmultiplied(
                                0,
                                0,
                                0,
                                pal.shadow_alpha,
                            ),
                        })
                        .inner_margin(egui::Margin::symmetric(30, 20))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("松开鼠标，安装 APK")
                                    .font(serif(21.0))
                                    .color(pal.text),
                            );
                        });
                });
        }
        if self.show_settings {
            self.settings_modal(ctx);
        }
        resize_edges(ctx);
    }
}

// ---------- UI pieces ----------

impl App {
    fn title_bar_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let rect = ui.max_rect();
        // Bottom hairline blending into sidebar/main surfaces.
        ui.painter().line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            egui::Stroke::new(1.0_f32, pal.border),
        );
        let maximized = ui
            .ctx()
            .input(|i| i.viewport().maximized)
            .unwrap_or(false);
        // Drag region: everything except the window buttons.
        let drag_rect = egui::Rect::from_min_max(
            rect.left_top(),
            egui::pos2(rect.right() - 138.0, rect.bottom()),
        );
        let drag = ui.interact(
            drag_rect,
            egui::Id::new("title-bar-drag"),
            egui::Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        // Left: W logo + serif wordmark.
        if let Some(logo) = &self.logo {
            let logo_rect = egui::Rect::from_min_size(
                egui::pos2(rect.left() + 14.0, rect.center().y - 11.0),
                egui::Vec2::splat(22.0),
            );
            ui.painter().image(
                logo.id(),
                logo_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
        ui.painter().text(
            egui::pos2(rect.left() + 44.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "WinDroid",
            serif(16.0),
            pal.text,
        );
        // Right: minimize / maximize-restore / close, CDS-subtle,
        // close gets the Windows red hover.
        let btn_w = 46.0;
        for (i, kind) in ["min", "max", "close"].iter().enumerate() {
            let btn_rect = egui::Rect::from_min_size(
                egui::pos2(rect.right() - btn_w * (3 - i) as f32, rect.top()),
                egui::Vec2::new(btn_w, rect.height()),
            );
            let response = ui.interact(
                btn_rect,
                egui::Id::new(("title-btn", kind)),
                egui::Sense::click(),
            );
            let hover_t = ui.ctx().animate_value_with_time(
                response.id.with("hover"),
                if response.hovered() { 1.0 } else { 0.0 },
                0.12,
            );
            if hover_t > 0.01 {
                let fill = if *kind == "close" {
                    egui::Color32::from_rgba_unmultiplied(
                        0xE8,
                        0x11,
                        0x23,
                        (255.0 * hover_t) as u8,
                    )
                } else {
                    egui::Color32::from_rgba_unmultiplied(
                        pal.hover.r(),
                        pal.hover.g(),
                        pal.hover.b(),
                        (pal.hover.a() as f32 * hover_t * 2.0).min(255.0) as u8,
                    )
                };
                ui.painter().rect_filled(btn_rect, 0, fill);
            }
            let glyph = if *kind == "close" && hover_t > 0.5 {
                egui::Color32::WHITE
            } else {
                pal.secondary
            };
            let c = btn_rect.center();
            let stroke = egui::Stroke::new(1.1_f32, glyph);
            match *kind {
                "min" => {
                    ui.painter().line_segment(
                        [egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x + 5.0, c.y)],
                        stroke,
                    );
                }
                "max" => {
                    if maximized {
                        let back = egui::Rect::from_center_size(
                            egui::pos2(c.x + 1.5, c.y - 1.5),
                            egui::Vec2::splat(8.0),
                        );
                        let front = egui::Rect::from_center_size(
                            egui::pos2(c.x - 1.5, c.y + 1.5),
                            egui::Vec2::splat(8.0),
                        );
                        ui.painter().rect_stroke(back, 1, stroke, egui::StrokeKind::Inside);
                        ui.painter().rect(
                            front,
                            1,
                            pal.surface0,
                            stroke,
                            egui::StrokeKind::Inside,
                        );
                    } else {
                        let r = egui::Rect::from_center_size(c, egui::Vec2::splat(9.0));
                        ui.painter().rect_stroke(r, 1, stroke, egui::StrokeKind::Inside);
                    }
                }
                _ => {
                    ui.painter().line_segment(
                        [egui::pos2(c.x - 5.0, c.y - 5.0), egui::pos2(c.x + 5.0, c.y + 5.0)],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [egui::pos2(c.x + 5.0, c.y - 5.0), egui::pos2(c.x - 5.0, c.y + 5.0)],
                        stroke,
                    );
                }
            }
            if response.clicked() {
                match *kind {
                    "min" => ui
                        .ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true)),
                    "max" => ui
                        .ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                    _ => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                }
            }
        }
    }

    fn sidebar_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        // Right-edge hairline divider only (no frame stroke).
        let rect = ui.max_rect();
        ui.painter().line_segment(
            [
                egui::pos2(rect.right(), rect.top()),
                egui::pos2(rect.right(), rect.bottom()),
            ],
            egui::Stroke::new(1.0_f32, pal.border),
        );
        ui.add_space(18.0);
        for (page, label) in [
            (Page::Apps, "应用"),
            (Page::Install, "安装 APK"),
            (Page::Settings, "设置"),
            (Page::Manual, "使用手册"),
        ] {
            let active = if page == Page::Settings {
                self.show_settings
            } else {
                self.page == page && !self.show_settings
            };
            if nav_item(ui, &pal, label, active) {
                if page == Page::Settings {
                    // Toggle: clicking 设置 while the modal is open
                    // closes it (re-opening stacked the dim layer
                    // and grayed the whole UI out).
                    self.show_settings = !self.show_settings;
                } else {
                    self.page = page;
                    self.show_settings = false;
                }
            }
            ui.add_space(2.0);
        }
        // Version pinned to the bottom.
        let remaining = ui.available_height();
        ui.add_space((remaining - 44.0).max(0.0));
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(
                egui::RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .size(11.0)
                    .color(pal.muted),
            );
        });
    }

    fn page_header(&mut self, ui: &mut egui::Ui, title: &str) {
        let pal = self.pal();
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(serif(26.0))
                    .color(pal.text),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                self.status_pill(ui);
            });
        });
        ui.add_space(20.0);
    }

    fn status_pill(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        let (label, color) = self.status.label(&pal);
        let busy = matches!(
            self.status,
            Status::Starting | Status::Stopping | Status::Deploying
        );
        egui::Frame::new()
            .fill(pal.surface2)
            .stroke(egui::Stroke::new(1.0_f32, pal.border))
            .corner_radius(255)
            .inner_margin(egui::Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (rect, _) =
                        ui.allocate_exact_size(egui::Vec2::splat(10.0), egui::Sense::hover());
                    let c = rect.center();
                    // CDS status dot: 6px, clay breathe (3s) when
                    // ready, blink (1.2s) while running.
                    let t = ui.ctx().input(|i| i.time);
                    let (radius, alpha) = if busy {
                        let phase = (t / 1.2).fract();
                        let a = if phase < 0.5 {
                            0.3 + 0.7 * (phase * 2.0)
                        } else {
                            1.0 - 0.7 * ((phase - 0.5) * 2.0)
                        };
                        (3.0, a as f32)
                    } else if self.status == Status::Ready {
                        let s = 0.86 + 0.14 * (0.5 + 0.5 * (t * std::f64::consts::TAU / 3.0).sin());
                        (3.0 * s as f32, 1.0)
                    } else {
                        (3.0, 1.0)
                    };
                    ui.painter().circle_filled(
                        c,
                        radius,
                        egui::Color32::from_rgba_unmultiplied(
                            color.r(),
                            color.g(),
                            color.b(),
                            (255.0 * alpha) as u8,
                        ),
                    );
                    ui.label(
                        egui::RichText::new(label)
                            .size(12.5)
                            .color(pal.secondary),
                    );
                });
            });
    }

    fn apps_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        self.page_header(ui, "应用");
        // Action row: primary start/stop, search, refresh.
        ui.horizontal(|ui| {
            match self.status {
                Status::Stopped => {
                    if accent_button(ui, &pal, "启动安卓").clicked() {
                        self.start_runtime(None);
                    }
                }
                Status::Ready => {
                    if soft_button(ui, &pal, "停止").clicked() {
                        self.stop_runtime();
                    }
                }
                Status::Starting => {
                    ui.add_enabled(false, egui::Button::new("启动中…"));
                }
                Status::Stopping => {
                    ui.add_enabled(false, egui::Button::new("停止中…"));
                }
                Status::Deploying => {
                    ui.add_enabled(false, egui::Button::new("部署中…"));
                }
                Status::NoRuntime => {
                    if accent_button(ui, &pal, "重新检测").clicked() {
                        self.redetect();
                    }
                }
            }
            ui.add_space(6.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("搜索应用")
                    .margin(egui::Margin::symmetric(14, 9))
                    .desired_width(220.0),
            );
            if self.status == Status::Ready && soft_button(ui, &pal, "刷新应用").clicked() {
                self.refresh_apps();
            }
        });
        ui.add_space(18.0);

        match self.status {
            Status::NoRuntime => {
                info_card(
                    ui,
                    &pal,
                    "还没找到运行时",
                    "把 runtime.zip 或 runtime 文件夹放到 WinDroid.exe 同一层，\
                     然后点「重新检测」。第一次会自动解压部署，需要几分钟；\
                     也可以下载运行时包后放到同一层再试。",
                );
            }
            Status::Deploying => {
                info_card(
                    ui,
                    &pal,
                    "正在部署运行时",
                    "正在解压并展开系统镜像，第一次需要几分钟，进度在下方日志里。\
                     部署完会自动就绪，不用重启。",
                );
            }
            _ => {
                let search = self.search.to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::new(14.0, 14.0);
                            // Pinned first: the real default launcher
                            // by its real name + icon (Lawnchair…),
                            // never a generic 「桌面」 tile.
                            let (home_label, home_pkg) = match &self.home_app {
                                Some(h) => (h.label.clone(), h.package.clone()),
                                None => ("桌面".to_string(), String::new()),
                            };
                            let home_icon = self.icons.get(&home_pkg);
                            if app_tile(
                                ui,
                                &pal,
                                &home_label,
                                if home_pkg.is_empty() {
                                    "安卓主屏幕"
                                } else {
                                    &home_pkg
                                },
                                true,
                                home_icon,
                            ) {
                                self.ensure_ready_then(Pending::Desktop);
                            }
                            for app in self.apps.clone() {
                                if !search.is_empty()
                                    && !app.label.to_lowercase().contains(&search)
                                    && !app.package.to_lowercase().contains(&search)
                                {
                                    continue;
                                }
                                let icon = self.icons.get(&app.package);
                                if app_tile(
                                    ui,
                                    &pal,
                                    &app.label,
                                    &app.package,
                                    false,
                                    icon,
                                ) {
                                    self.ensure_ready_then(Pending::Launch(
                                        app.package.clone(),
                                    ));
                                }
                            }
                        });
                        if self.apps.is_empty() {
                            ui.add_space(14.0);
                            ui.label(
                                egui::RichText::new(if self.status == Status::Ready {
                                    "还没读到应用列表，点「刷新应用」再试"
                                } else {
                                    "启动安卓后这里会显示已安装的应用"
                                })
                                .size(13.5)
                                .color(pal.muted),
                            );
                        }
                    });
            }
        }
    }

    fn install_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        self.page_header(ui, "安装 APK");
        // Big soft drop card.
        let (rect, _) = ui.allocate_exact_size(
            egui::Vec2::new(ui.available_width(), 240.0),
            egui::Sense::hover(),
        );
        ui.painter().rect(
            rect,
            20,
            pal.surface2,
            egui::Stroke::new(1.0_f32, pal.border),
            egui::StrokeKind::Inside,
        );
        ui.painter().rect(
            rect.shrink(10.0),
            14,
            egui::Color32::TRANSPARENT,
            egui::Stroke::new(
                1.0_f32,
                egui::Color32::from_rgba_unmultiplied(
                    pal.accent.r(),
                    pal.accent.g(),
                    pal.accent.b(),
                    90,
                ),
            ),
            egui::StrokeKind::Inside,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.center().y - 34.0),
            egui::Align2::CENTER_CENTER,
            "把 APK 拖到窗口任意位置",
            serif(23.0),
            pal.text,
        );
        ui.painter().text(
            egui::pos2(rect.center().x, rect.center().y - 2.0),
            egui::Align2::CENTER_CENTER,
            "松开鼠标即可安装，安卓没启动会自动先开机",
            egui::FontId::proportional(13.5),
            pal.muted,
        );
        // Button centered under the text, via a child Ui.
        let btn_rect = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.center().y + 48.0),
            egui::Vec2::new(180.0, 42.0),
        );
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(btn_rect)
                .layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        if accent_button(&mut child, &pal, "选择 APK 文件").clicked() {
            if let Some(path) = rfd::FileDialog::new()
                .set_title("选择 APK")
                .add_filter("APK", &["apk"])
                .pick_file()
            {
                self.ensure_ready_then(Pending::Install(path));
            }
        }
        ui.add_space(16.0);
        ui.label(
            egui::RichText::new(
                "提示：32 位 ARM 应用（如旧版微信）在 64 位镜像上会闪退，\
                 请装 64 位版 APK。安装结果和失败原因会显示在下方日志。",
            )
            .size(13.0)
            .color(pal.secondary),
        );
    }

    /// Claude-Desktop-style settings modal: dimmed background, big
    /// soft-rounded card, left nav with search, right content rows.
    fn settings_modal(&mut self, ctx: &egui::Context) {
        let pal = self.pal();
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_settings = false;
            return;
        }
        let screen = ctx.screen_rect();
        // Dimmed backdrop; click outside the card closes.
        // Dim MUST be a lower order than the card: egui raises
        // same-order areas when interacted with, so a Foreground dim
        // ended up above the card after a few opens and grayed out
        // everything, card included.
        egui::Area::new(egui::Id::new("settings-dim"))
            .fixed_pos(screen.left_top())
            .order(egui::Order::Middle)
            .show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(screen.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    rect,
                    0,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, 96),
                );
                if response.clicked() {
                    self.show_settings = false;
                }
            });
        if !self.show_settings {
            return;
        }
        let card_size = egui::Vec2::new(
            (screen.width() - 96.0).min(900.0),
            (screen.height() - 96.0).min(640.0),
        );
        let card = egui::Rect::from_center_size(screen.center(), card_size);
        let mut changed = false;
        let mut theme_changed = false;
        egui::Area::new(egui::Id::new("settings-modal"))
            .fixed_pos(card.left_top())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(card_size, egui::Sense::hover());
                // Card: radius 24, hairline, popover shadow.
                ui.painter().rect_filled(
                    rect.translate(egui::Vec2::new(0.0, 10.0)),
                    24,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
                );
                ui.painter().rect(
                    rect,
                    24,
                    pal.surface2,
                    egui::Stroke::new(1.0_f32, pal.border),
                    egui::StrokeKind::Inside,
                );
                // Left nav column surface.
                let nav_w = 228.0;
                let nav_rect = egui::Rect::from_min_size(
                    rect.left_top(),
                    egui::Vec2::new(nav_w, rect.height()),
                );
                ui.painter().rect_filled(nav_rect, 24, pal.surface0);
                ui.painter().rect_filled(
                    egui::Rect::from_min_max(
                        egui::pos2(nav_rect.right() - 24.0, nav_rect.top()),
                        nav_rect.right_bottom(),
                    ),
                    0,
                    pal.surface0,
                );
                ui.painter().line_segment(
                    [nav_rect.right_top(), nav_rect.right_bottom()],
                    egui::Stroke::new(1.0_f32, pal.border),
                );
                // Search box (soft rounded, gray fill).
                let search_rect = egui::Rect::from_min_size(
                    egui::pos2(nav_rect.left() + 16.0, nav_rect.top() + 18.0),
                    egui::Vec2::new(nav_w - 32.0, 40.0),
                );
                let mut search_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(search_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                );
                search_ui.add(
                    egui::TextEdit::singleline(&mut self.settings_search)
                        .hint_text("搜索设置")
                        .margin(egui::Margin::symmetric(14, 9))
                        .desired_width(nav_w - 32.0),
                );
                // Nav items.
                let sections = ["运行时与环境", "性能与资源", "显示", "实验室"];
                let mut y = nav_rect.top() + 74.0;
                for (i, label) in sections.iter().enumerate() {
                    if !self.settings_search.is_empty()
                        && !label.contains(self.settings_search.trim())
                    {
                        continue;
                    }
                    let item = egui::Rect::from_min_size(
                        egui::pos2(nav_rect.left() + 12.0, y),
                        egui::Vec2::new(nav_w - 24.0, 40.0),
                    );
                    let response = ui.interact(
                        item,
                        egui::Id::new(("settings-nav", i)),
                        egui::Sense::click(),
                    );
                    let hover_t = ui.ctx().animate_value_with_time(
                        response.id.with("hover"),
                        if response.hovered() { 1.0 } else { 0.0 },
                        0.15,
                    );
                    if i == self.settings_section {
                        ui.painter().rect_filled(item, 12, pal.selected);
                    } else if hover_t > 0.01 {
                        ui.painter().rect_filled(
                            item,
                            12,
                            egui::Color32::from_rgba_unmultiplied(
                                pal.hover.r(),
                                pal.hover.g(),
                                pal.hover.b(),
                                (pal.hover.a() as f32 * hover_t) as u8,
                            ),
                        );
                    }
                    // Small line icon: ring + dot, clay when selected.
                    let icon_c = egui::pos2(item.left() + 20.0, item.center().y);
                    let icon_color = if i == self.settings_section {
                        pal.accent
                    } else {
                        pal.muted
                    };
                    ui.painter().circle_stroke(
                        icon_c,
                        7.0,
                        egui::Stroke::new(1.2_f32, icon_color),
                    );
                    ui.painter().circle_filled(icon_c, 2.2, icon_color);
                    ui.painter().text(
                        egui::pos2(item.left() + 38.0, item.center().y),
                        egui::Align2::LEFT_CENTER,
                        *label,
                        egui::FontId::proportional(14.0),
                        if i == self.settings_section {
                            pal.text
                        } else {
                            pal.secondary
                        },
                    );
                    if response.clicked() {
                        self.settings_section = i;
                    }
                    y += 44.0;
                }
                // Close X top-right.
                let close_rect = egui::Rect::from_min_size(
                    egui::pos2(rect.right() - 48.0, rect.top() + 12.0),
                    egui::Vec2::splat(32.0),
                );
                let close = ui.interact(
                    close_rect,
                    egui::Id::new("settings-close"),
                    egui::Sense::click(),
                );
                if close.hovered() {
                    ui.painter().rect_filled(close_rect, 10, pal.hover);
                }
                let cc = close_rect.center();
                let x_stroke = egui::Stroke::new(1.3_f32, pal.secondary);
                ui.painter().line_segment(
                    [egui::pos2(cc.x - 5.0, cc.y - 5.0), egui::pos2(cc.x + 5.0, cc.y + 5.0)],
                    x_stroke,
                );
                ui.painter().line_segment(
                    [egui::pos2(cc.x + 5.0, cc.y - 5.0), egui::pos2(cc.x - 5.0, cc.y + 5.0)],
                    x_stroke,
                );
                if close.clicked() {
                    self.show_settings = false;
                }
                // Right content.
                let content_rect = egui::Rect::from_min_max(
                    egui::pos2(nav_rect.right() + 32.0, rect.top() + 28.0),
                    egui::pos2(rect.right() - 32.0, rect.bottom() - 24.0),
                );
                let mut content = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                content.label(
                    egui::RichText::new(sections[self.settings_section])
                        .font(serif(22.0))
                        .color(pal.text),
                );
                content.add_space(20.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(&mut content, |ui| match self.settings_section {
                        0 => {
                            setting_row(ui, &pal, "运行时状态", None, |ui| {
                                let (label, _) = self.status.label(&pal);
                                ui.label(egui::RichText::new(label).color(pal.text));
                            });
                            let path_text = match &self.runtime {
                                Some(rt) => rt.root.display().to_string(),
                                None => "未找到（把 runtime.zip 放到 exe 同一层）".to_string(),
                            };
                            setting_row(ui, &pal, "运行时位置", Some(&path_text), |ui| {
                                if soft_button(ui, &pal, "重新检测").clicked() {
                                    self.redetect();
                                }
                            });
                            setting_row(
                                ui,
                                &pal,
                                "模拟器窗口最小化启动",
                                Some("开机后模拟器窗口先最小化，点应用或桌面时再打开"),
                                |ui| {
                                    if toggle_switch(
                                        ui,
                                        &pal,
                                        &mut self.settings.emu_minimized,
                                    )
                                    .changed()
                                    {
                                        changed = true;
                                        if self.settings.emu_minimized {
                                            // Apply right away, once.
                                            self.emu_minimized_done = false;
                                        }
                                    }
                                },
                            );
                        }
                        1 => {
                            setting_row(
                                ui,
                                &pal,
                                "GPU 渲染",
                                Some("host 最快；画面黑屏时换 swangle / software"),
                                |ui| {
                                    egui::ComboBox::from_id_salt("gpu-mode")
                                        .selected_text(self.settings.gpu.clone())
                                        .width(170.0)
                                        .show_ui(ui, |ui| {
                                            for g in GPU_MODES {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.settings.gpu,
                                                        g.to_string(),
                                                        g,
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                        });
                                },
                            );
                            setting_row(ui, &pal, "内存", Some("改完重启安卓生效"), |ui| {
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut self.settings.memory_mb)
                                            .range(1024..=16384)
                                            .suffix(" MB"),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                            setting_row(ui, &pal, "核心数", None, |ui| {
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut self.settings.cores)
                                            .range(1..=16)
                                            .suffix(" 核"),
                                    )
                                    .changed()
                                {
                                    changed = true;
                                }
                            });
                        }
                        2 => {
                            setting_row(
                                ui,
                                &pal,
                                "分辨率",
                                Some("密度随分辨率联动，字不会太小"),
                                |ui| {
                                    let (w, h, dpi) = self.settings.screen();
                                    egui::ComboBox::from_id_salt("resolution")
                                        .selected_text(format!("{w}×{h} @{dpi}dpi"))
                                        .width(190.0)
                                        .show_ui(ui, |ui| {
                                            for (i, (w, h, dpi)) in
                                                RESOLUTIONS.iter().enumerate()
                                            {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.settings.resolution,
                                                        i,
                                                        format!("{w}×{h} @{dpi}dpi"),
                                                    )
                                                    .changed()
                                                {
                                                    changed = true;
                                                }
                                            }
                                        });
                                },
                            );
                            setting_row(
                                ui,
                                &pal,
                                "最大字体",
                                Some("开机自动把安卓字体调到最大，立即生效"),
                                |ui| {
                                    if toggle_switch(ui, &pal, &mut self.settings.max_font)
                                        .changed()
                                    {
                                        changed = true;
                                        if self.status == Status::Ready {
                                            if let Some(rt) = self.runtime.clone() {
                                                let max = self.settings.max_font;
                                                std::thread::spawn(move || {
                                                    let _ =
                                                        Adb::new(&rt).set_font_scale(max);
                                                });
                                            }
                                        }
                                    }
                                },
                            );
                            setting_row(
                                ui,
                                &pal,
                                "主题自动切换",
                                Some("07:00–19:00 暖阳，其余时间深夜"),
                                |ui| {
                                    if toggle_switch(ui, &pal, &mut self.settings.theme_auto)
                                        .changed()
                                    {
                                        changed = true;
                                        theme_changed = true;
                                    }
                                },
                            );
                            setting_row(
                                ui,
                                &pal,
                                "主题",
                                Some(if self.settings.theme_auto {
                                    "自动切换开启时按时间走"
                                } else {
                                    "手动选择，立即生效"
                                }),
                                |ui| {
                                    let auto = self.settings.theme_auto;
                                    ui.add_enabled_ui(!auto, |ui| {
                                        if segmented(
                                            ui,
                                            &pal,
                                            &["暖阳", "深夜"],
                                            if self.settings.theme_dark { 1 } else { 0 },
                                        )
                                        .is_some_and(|i| {
                                            (i == 1) != self.settings.theme_dark
                                        }) {
                                            self.settings.theme_dark =
                                                !self.settings.theme_dark;
                                            changed = true;
                                            theme_changed = true;
                                        }
                                    });
                                },
                            );
                            setting_row(
                                ui,
                                &pal,
                                "重新运行引导",
                                Some("回到首次启动的引导界面（选语言、运行时、选项）"),
                                |ui| {
                                    if soft_button(ui, &pal, "重新运行").clicked() {
                                        self.show_settings = false;
                                        self.settings.onboarding_done = false;
                                        self.settings.save();
                                        self.ob_step = 0;
                                    }
                                },
                            );
                        }
                        _ => {
                            ui.label(
                                egui::RichText::new(
                                    "Magisk 一键 root、共享文件夹、摄像头与麦克风设置\
                                     正在路上，后续版本加入。",
                                )
                                .size(13.5)
                                .color(pal.secondary),
                            );
                        }
                    });
            });
        if changed {
            self.settings.save();
        }
        if theme_changed {
            self.refresh_theme(ctx, true);
        }
    }

    fn manual_page(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        self.page_header(ui, "使用手册");
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (title, body) in MANUAL {
                    ui.label(
                        egui::RichText::new(*title)
                            .font(serif(19.0))
                            .color(pal.text),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(*body)
                            .size(13.5)
                            .color(pal.secondary),
                    );
                    ui.add_space(22.0);
                }
            });
    }

    fn hint_bar_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        // Top-edge hairline divider only (no frame stroke).
        let rect = ui.max_rect();
        ui.painter().line_segment(
            [
                egui::pos2(rect.left() - 18.0, rect.top() - 7.0),
                egui::pos2(rect.right() + 18.0, rect.top() - 7.0),
            ],
            egui::Stroke::new(1.0_f32, pal.border),
        );
        ui.horizontal(|ui| {
            let (_, color) = self.status.label(&pal);
            let (rect, _) =
                ui.allocate_exact_size(egui::Vec2::splat(10.0), egui::Sense::hover());
            ui.painter().circle_filled(rect.center(), 3.0, color);
            ui.label(
                egui::RichText::new(self.status.hint())
                    .size(12.5)
                    .color(pal.secondary),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if self.show_log { "收起日志" } else { "日志" };
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new(label).size(12.5).color(pal.muted),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    self.show_log = !self.show_log;
                }
            });
        });
    }

    fn log_ui(&mut self, ui: &mut egui::Ui) {
        let pal = self.pal();
        egui::Frame::new()
            .fill(pal.surface2)
            .stroke(egui::Stroke::new(1.0_f32, pal.border))
            .corner_radius(20)
            .inner_margin(egui::Margin::symmetric(18, 12))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .max_height(96.0)
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in &self.log {
                            ui.label(
                                egui::RichText::new(line)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(pal.secondary),
                            );
                        }
                    });
            });
    }
}

const MANUAL: &[(&str, &str)] = &[
    (
        "快速开始",
        "点「启动安卓」等状态变成「运行时已就绪」，然后在应用页点任意应用图标即可打开。\
         安卓画面在模拟器窗口里，点应用会在那个窗口里切换。关掉 WinDroid 窗口会自动\
         停掉模拟器并清理相关进程，不用手动杀。",
    ),
    (
        "运行时放哪",
        "把 runtime.zip 或 runtime 文件夹放到 WinDroid.exe 同一层即可，第一次启动会\
         自动解压并展开系统镜像（需要几分钟，进度看日志）。已经装过旧版 WinDroid 的，\
         旧运行时和安卓数据也会被自动找到并共用，已装应用不用重装。",
    ),
    (
        "安装应用",
        "把 APK 文件拖到窗口任意位置松开，或在「安装 APK」页选择文件。安卓没启动会\
         自动先开机。注意 32 位 ARM 应用（如旧版微信）在 64 位镜像上会闪退，请装\
         64 位版 APK。",
    ),
    (
        "画面与性能",
        "设置里可以改分辨率、GPU 渲染和内存，改完重启安卓生效。画面黑屏或花屏时，\
         把 GPU 渲染换成 swangle 或 software 再试。字体太小就开「最大字体」，开机自动\
         调到最大。",
    ),
    (
        "常见问题",
        "启动失败先看下方日志，模拟器原始日志在 %APPDATA%\\windroid\\rust-emulator.log。\
         adb 显示 offline 多半是旧快照里的未授权状态，清空安卓数据或用旧版的修复授权\
         后重试。不要和旧版 WinDroid 同时开，两个共用同一份安卓数据会打架。",
    ),
];


/// Frameless windows lose the OS resize border on Windows, so add
/// invisible 6px resize handles on every edge/corner.
fn resize_edges(ctx: &egui::Context) {
    if ctx.input(|i| i.viewport().maximized).unwrap_or(false) {
        return;
    }
    let rect = ctx.screen_rect();
    let t = 6.0;
    let edges: [(egui::Rect, egui::ResizeDirection, egui::CursorIcon); 8] = [
        (
            egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), rect.top() + t)),
            egui::ResizeDirection::North,
            egui::CursorIcon::ResizeNorth,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - t), rect.right_bottom()),
            egui::ResizeDirection::South,
            egui::CursorIcon::ResizeSouth,
        ),
        (
            egui::Rect::from_min_max(egui::pos2(rect.right() - t, rect.top()), rect.right_bottom()),
            egui::ResizeDirection::East,
            egui::CursorIcon::ResizeEast,
        ),
        (
            egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.left() + t, rect.bottom())),
            egui::ResizeDirection::West,
            egui::CursorIcon::ResizeWest,
        ),
        (
            egui::Rect::from_min_size(rect.left_top(), egui::Vec2::splat(t * 2.0)),
            egui::ResizeDirection::NorthWest,
            egui::CursorIcon::ResizeNorthWest,
        ),
        (
            egui::Rect::from_min_size(
                egui::pos2(rect.right() - t * 2.0, rect.top()),
                egui::Vec2::splat(t * 2.0),
            ),
            egui::ResizeDirection::NorthEast,
            egui::CursorIcon::ResizeNorthEast,
        ),
        (
            egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.bottom() - t * 2.0),
                egui::Vec2::splat(t * 2.0),
            ),
            egui::ResizeDirection::SouthWest,
            egui::CursorIcon::ResizeSouthWest,
        ),
        (
            egui::Rect::from_min_size(
                egui::pos2(rect.right() - t * 2.0, rect.bottom() - t * 2.0),
                egui::Vec2::splat(t * 2.0),
            ),
            egui::ResizeDirection::SouthEast,
            egui::CursorIcon::ResizeSouthEast,
        ),
    ];
    egui::Area::new(egui::Id::new("resize-edges"))
        .fixed_pos(rect.left_top())
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            for (i, (edge, dir, cursor)) in edges.iter().enumerate() {
                let response = ui.interact(
                    *edge,
                    egui::Id::new(("resize-edge", i)),
                    egui::Sense::drag(),
                );
                if response.hovered() {
                    ui.ctx().set_cursor_icon(*cursor);
                }
                if response.drag_started() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::BeginResize(*dir));
                }
            }
        });
}

// ---------- Widgets (CDS tokens) ----------

/// CDS sidebar item: 32px row, radius 8, ghost hover (alpha-1),
/// selected alpha-2 fill, secondary text -> primary. No accent bar.
fn nav_item(ui: &mut egui::Ui, pal: &Palette, label: &str, active: bool) -> bool {
    let width = ui.available_width() - 20.0;
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::new(width, 36.0), egui::Sense::click());
    let rect = rect.translate(egui::Vec2::new(10.0, 0.0));
    // Ghost hover transition ~150ms (cds-hover-ghost).
    let hover_t = ui.ctx().animate_value_with_time(
        response.id.with("hover"),
        if response.hovered() { 1.0 } else { 0.0 },
        0.15,
    );
    if active {
        ui.painter().rect_filled(rect, 12, pal.selected);
    } else if hover_t > 0.01 {
        let fill = egui::Color32::from_rgba_unmultiplied(
            pal.hover.r(),
            pal.hover.g(),
            pal.hover.b(),
            (pal.hover.a() as f32 * hover_t) as u8,
        );
        ui.painter().rect_filled(rect, 12, fill);
    }
    let press = press_scale(ui, &response);
    let text_rect = shrink_center(rect, press);
    ui.painter().text(
        egui::pos2(text_rect.left() + 12.0, text_rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(14.0),
        if active { pal.text } else { pal.secondary },
    );
    response.clicked()
}

/// CDS button squish: press collapses to 0.975 in 60ms, spring back.
fn press_scale(ui: &egui::Ui, response: &egui::Response) -> f32 {
    let down = response.is_pointer_button_down_on();
    ui.ctx().animate_value_with_time(
        response.id.with("press"),
        if down { 0.975 } else { 1.0 },
        if down { 0.06 } else { 0.2 },
    )
}

fn shrink_center(rect: egui::Rect, scale: f32) -> egui::Rect {
    if (scale - 1.0).abs() < 0.001 {
        return rect;
    }
    egui::Rect::from_center_size(rect.center(), rect.size() * scale)
}

/// Custom-painted CDS button: radius 8 (btn-md), height 32
/// (h-control), hover shade lerp 150ms, press squish 0.975.
fn cds_button(
    ui: &mut egui::Ui,
    _pal: &Palette,
    text: &str,
    fill: egui::Color32,
    fill_hover: egui::Color32,
    text_color: egui::Color32,
    stroke: Option<egui::Color32>,
) -> egui::Response {
    let font = egui::FontId::proportional(13.5);
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), text_color);
    let size = egui::Vec2::new((galley.size().x + 36.0).max(80.0), 38.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    let hover_t = ui.ctx().animate_value_with_time(
        response.id.with("hover"),
        if response.hovered() { 1.0 } else { 0.0 },
        0.15,
    );
    let face = shrink_center(rect, press_scale(ui, &response));
    ui.painter().rect(
        face,
        14,
        lerp_color(fill, fill_hover, hover_t),
        egui::Stroke::new(1.0_f32, stroke.unwrap_or(egui::Color32::TRANSPARENT)),
        egui::StrokeKind::Inside,
    );
    ui.painter().text(
        face.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        text_color,
    );
    response
}

/// Brand button: fill #c6613f, hover #d97757 (CDS fill-brand chain).
fn accent_button(ui: &mut egui::Ui, pal: &Palette, text: &str) -> egui::Response {
    cds_button(
        ui,
        pal,
        text,
        pal.accent_fill,
        pal.accent_hover,
        egui::Color32::WHITE,
        None,
    )
}

/// Secondary button: white card surface + hairline; hover deepens
/// the fill a touch (opaque — lerping to an alpha gray made it a
/// translucent slab).
fn soft_button(ui: &mut egui::Ui, pal: &Palette, text: &str) -> egui::Response {
    cds_button(
        ui,
        pal,
        text,
        pal.control,
        pal.control_hover,
        pal.text,
        Some(pal.border),
    )
}

/// Soft icon tint derived deterministically from the package name:
/// muted editorial pastels (clay / sage / sand / slate / rose /
/// olive), light fill + deep letter in 暖阳， deep fill + pale
/// letter in 深夜. Placeholder until real icons are extracted —
/// but designed, not a random gray box.
fn icon_tint(pal: &Palette, seed: &str) -> (egui::Color32, egui::Color32) {
    // (light fill, deep letter, dark fill, pale letter)
    const TINTS: [(u32, u32, u32, u32); 6] = [
        (0xF3E2D8, 0xB45A38, 0x3D2A22, 0xE8A583), // clay
        (0xE2EAD9, 0x5C7350, 0x2A3324, 0xA9C29A), // sage
        (0xF1E8D2, 0x8A6D3B, 0x38301F, 0xD9BE8C), // sand
        (0xDCE4EC, 0x4A6572, 0x26313A, 0x9DB8C6), // slate
        (0xF2DEE2, 0x96505F, 0x3A272C, 0xD69AA6), // rose
        (0xE6E4D8, 0x6B6A4E, 0x323126, 0xBDBB9E), // olive
    ];
    let mut hash: u32 = 2166136261;
    for b in seed.bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(16777619);
    }
    let (lf, dl, df, pl) = TINTS[(hash % 6) as usize];
    let c = |v: u32| {
        egui::Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
    };
    if pal.dark {
        (c(df), c(pl))
    } else {
        (c(lf), c(dl))
    }
}

fn app_tile(
    ui: &mut egui::Ui,
    pal: &Palette,
    title: &str,
    subtitle: &str,
    accent: bool,
    icon: Option<&egui::TextureHandle>,
) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::new(188.0, 136.0), egui::Sense::click());
    // Card hover: translateY(-1.5px) + border-strong, 200ms swift.
    let hover_t = ui.ctx().animate_value_with_time(
        response.id.with("hover"),
        if response.hovered() { 1.0 } else { 0.0 },
        0.2,
    );
    let lift = hover_t * 1.5;
    let card = shrink_center(
        rect.translate(egui::Vec2::new(0.0, -lift)),
        press_scale(ui, &response),
    );
    // Panel shadow: hairline ring + soft drop (shadow-sm).
    ui.painter().rect_filled(
        card.translate(egui::Vec2::new(0.0, 2.0 + lift)),
        20,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
    );
    let border = lerp_color(pal.border, pal.border_strong, hover_t);
    ui.painter().rect(
        card,
        20,
        pal.surface2,
        egui::Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    // Icon: 48px soft-tinted rounded square, serif initial.
    let icon_rect = egui::Rect::from_min_size(
        egui::pos2(card.left() + 20.0, card.top() + 20.0),
        egui::Vec2::splat(48.0),
    );
    let (icon_fill, icon_letter) = if accent {
        (pal.accent_fill, egui::Color32::WHITE)
    } else {
        icon_tint(pal, subtitle)
    };
    ui.painter().rect_filled(icon_rect, 16, icon_fill);
    if let Some(tex) = icon {
        // Real app icon, rounded to match the tile language. The
        // tinted square shows through transparent icon corners.
        egui::Image::new((tex.id(), icon_rect.size()))
            .corner_radius(16)
            .paint_at(ui, icon_rect);
    } else {
        let initial: String =
            title.chars().take(1).collect::<String>().to_uppercase();
        ui.painter().text(
            icon_rect.center(),
            egui::Align2::CENTER_CENTER,
            initial,
            serif(22.0),
            icon_letter,
        );
    }
    // Long names shrink instead of truncating with … (broken look).
    let name_size = match title.chars().count() {
        0..=10 => 16.5,
        11..=14 => 14.5,
        15..=18 => 12.5,
        _ => 11.0,
    };
    ui.painter().text(
        egui::pos2(card.left() + 20.0, card.top() + 82.0),
        egui::Align2::LEFT_TOP,
        title,
        serif(name_size),
        pal.text,
    );
    let sub: String = {
        let max = 27;
        if subtitle.chars().count() > max {
            subtitle.chars().take(max - 1).collect::<String>() + "…"
        } else {
            subtitle.to_string()
        }
    };
    ui.painter().text(
        egui::pos2(card.left() + 20.0, card.top() + 106.0),
        egui::Align2::LEFT_TOP,
        sub,
        egui::FontId::proportional(11.5),
        pal.muted,
    );
    response.clicked()
}

fn info_card(ui: &mut egui::Ui, pal: &Palette, title: &str, body: &str) {
    egui::Frame::new()
        .fill(pal.surface2)
        .stroke(egui::Stroke::new(1.0_f32, pal.border))
        .corner_radius(20)
        .shadow(egui::epaint::Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
        })
        .inner_margin(egui::Margin::same(24))
        .show(ui, |ui| {
            ui.label(
                egui::RichText::new(title)
                    .font(serif(20.0))
                    .color(pal.text),
            );
            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(body)
                    .size(13.5)
                    .color(pal.secondary),
            );
        });
}

fn setting_row(
    ui: &mut egui::Ui,
    pal: &Palette,
    label: &str,
    desc: Option<&str>,
    add_control: impl FnOnce(&mut egui::Ui),
) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(egui::RichText::new(label).size(14.0).color(pal.text));
            if let Some(desc) = desc {
                ui.label(egui::RichText::new(desc).size(12.0).color(pal.muted));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            add_control(ui);
        });
    });
    ui.add_space(14.0);
    let rect = ui.max_rect();
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), ui.cursor().top()),
            egui::pos2(rect.right(), ui.cursor().top()),
        ],
        egui::Stroke::new(1.0_f32, pal.border),
    );
    ui.add_space(14.0);
}

/// CDS-style switch: pill track, clay when on, white knob w/ shadow.
fn toggle_switch(ui: &mut egui::Ui, pal: &Palette, on: &mut bool) -> egui::Response {
    let (rect, mut response) =
        ui.allocate_exact_size(egui::Vec2::new(42.0, 24.0), egui::Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_value_with_time(
        response.id.with("toggle"),
        if *on { 1.0 } else { 0.0 },
        0.15,
    );
    let track_off = if pal.dark {
        egui::Color32::from_rgba_unmultiplied(255, 255, 255, 36)
    } else {
        egui::Color32::from_rgba_unmultiplied(11, 11, 11, 31)
    };
    let track = lerp_color(track_off, pal.accent_fill, t);
    let face = shrink_center(rect, press_scale(ui, &response));
    ui.painter().rect_filled(face, 255, track);
    let knob_x = face.left() + 12.0 + t * (face.width() - 24.0);
    ui.painter().circle_filled(
        egui::pos2(knob_x, face.center().y + 1.0),
        9.0,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 40),
    );
    ui.painter()
        .circle_filled(egui::pos2(knob_x, face.center().y), 9.0, egui::Color32::WHITE);
    response
}

/// CDS segmented control: 999px track (black 6% / white 8%), 1px
/// inset, sliding thumb (white / #2c2c2a) with hairline + shadow,
/// 120ms snap motion. Returns the clicked index.
fn segmented(
    ui: &mut egui::Ui,
    pal: &Palette,
    options: &[&str],
    selected: usize,
) -> Option<usize> {
    let seg_w = 78.0;
    let height = 32.0;
    let total_w = seg_w * options.len() as f32;
    let (rect, response) =
        ui.allocate_exact_size(egui::Vec2::new(total_w, height), egui::Sense::click());
    ui.painter().rect_filled(rect, 255, pal.seg_track);
    // Sliding thumb, animated toward the selected segment.
    let thumb_pos = ui.ctx().animate_value_with_time(
        response.id.with("thumb"),
        selected as f32,
        0.12,
    );
    let thumb = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 1.0 + thumb_pos * seg_w, rect.top() + 1.0),
        egui::Vec2::new(seg_w - 2.0, height - 2.0),
    );
    ui.painter().rect_filled(
        thumb.translate(egui::Vec2::new(0.0, 1.0)),
        255,
        egui::Color32::from_rgba_unmultiplied(0, 0, 0, 24),
    );
    ui.painter().rect(
        thumb,
        255,
        pal.seg_thumb,
        egui::Stroke::new(1.0_f32, pal.border),
        egui::StrokeKind::Inside,
    );
    let mut clicked = None;
    for (i, label) in options.iter().enumerate() {
        let seg = egui::Rect::from_min_size(
            egui::pos2(rect.left() + i as f32 * seg_w, rect.top()),
            egui::Vec2::new(seg_w, height),
        );
        let seg_response = ui.interact(seg, response.id.with(i), egui::Sense::click());
        ui.painter().text(
            seg.center(),
            egui::Align2::CENTER_CENTER,
            *label,
            egui::FontId::proportional(13.0),
            if i == selected {
                pal.text
            } else {
                pal.secondary
            },
        );
        if seg_response.clicked() && i != selected {
            clicked = Some(i);
        }
    }
    clicked
}


// ---------- Onboarding (first run) ----------
//
// Step 1 language (default English, applies immediately to this
// flow), then welcome -> runtime setup (real deploy progress) ->
// options (Play / Magisk / Lawnchair / theme, saved and applied)
// -> done. Same CDS design language as the main UI: soft rounded
// card, hairlines, serif headings, both themes. Skip on every step.

struct ObStrings {
    welcome_title: &'static str,
    welcome_body: &'static str,
    runtime_title: &'static str,
    runtime_found: &'static str,
    runtime_deploying: &'static str,
    runtime_missing: &'static str,
    redetect: &'static str,
    options_title: &'static str,
    play: &'static str,
    play_desc: &'static str,
    magisk: &'static str,
    magisk_desc: &'static str,
    lawnchair: &'static str,
    lawnchair_desc: &'static str,
    theme: &'static str,
    theme_auto: &'static str,
    done_title: &'static str,
    done_body: &'static str,
    back: &'static str,
    next: &'static str,
    skip: &'static str,
    finish: &'static str,
    language_title: &'static str,
}

fn ob_strings(lang: &str) -> ObStrings {
    match lang {
        "zh" => ObStrings {
            welcome_title: "欢迎使用 WinDroid",
            welcome_body: "在 Windows 上运行安卓应用，每个应用自己的窗口，自带 Play 商店和 root。先花一分钟把运行时和选项配好。",
            runtime_title: "安卓运行时",
            runtime_found: "运行时已就绪，可以直接开始。",
            runtime_deploying: "正在部署运行时（解压并展开系统镜像），第一次需要几分钟，进度如下。",
            runtime_missing: "还没找到运行时。把 runtime.zip 或 runtime 文件夹放到 WinDroid.exe 同一层，然后点重新检测。",
            redetect: "重新检测",
            options_title: "选项",
            play: "Play 商店",
            play_desc: "默认开启，系统镜像自带 Google Play。",
            magisk: "Magisk root",
            magisk_desc: "开机后可在实验室里一键配置，需要在 Magisk 里点一下确认。",
            lawnchair: "安装 Lawnchair 桌面",
            lawnchair_desc: "开源桌面，引导时先下载好，首次开机装好并设为默认。",
            theme: "主题",
            theme_auto: "自动",
            done_title: "都配好了",
            done_body: "点完成进入主界面，启动安卓后应用会列出来。",
            back: "上一步",
            next: "下一步",
            skip: "跳过",
            finish: "完成",
            language_title: "选择语言",
        },
        "de" => ObStrings {
            welcome_title: "Willkommen bei WinDroid",
            welcome_body: "Android-Apps unter Windows, jede in ihrem eigenen Fenster, mit Play Store und Root. Eine Minute Einrichtung genügt.",
            runtime_title: "Android-Laufzeit",
            runtime_found: "Die Laufzeit ist bereit.",
            runtime_deploying: "Laufzeit wird eingerichtet (System-Image wird entpackt), das dauert beim ersten Mal einige Minuten.",
            runtime_missing: "Keine Laufzeit gefunden. Lege runtime.zip oder den Ordner runtime neben WinDroid.exe und prüfe erneut.",
            redetect: "Erneut prüfen",
            options_title: "Optionen",
            play: "Play Store",
            play_desc: "Standardmäßig an, im System-Image enthalten.",
            magisk: "Magisk Root",
            magisk_desc: "Nach dem Start im Labor einrichten, ein Tipp in Magisk nötig.",
            lawnchair: "Lawnchair installieren",
            lawnchair_desc: "Open-Source-Launcher, wird beim ersten Start installiert und als Standard gesetzt.",
            theme: "Design",
            theme_auto: "Auto",
            done_title: "Alles bereit",
            done_body: "Fertig antippen, Android starten, Apps erscheinen in der Liste.",
            back: "Zurück",
            next: "Weiter",
            skip: "Überspringen",
            finish: "Fertig",
            language_title: "Sprache wählen",
        },
        "es" => ObStrings {
            welcome_title: "Bienvenido a WinDroid",
            welcome_body: "Apps de Android en Windows, cada una en su ventana, con Play Store y root. Un minuto de configuración.",
            runtime_title: "Entorno Android",
            runtime_found: "El entorno está listo.",
            runtime_deploying: "Configurando el entorno (descomprimiendo la imagen del sistema), la primera vez tarda unos minutos.",
            runtime_missing: "No se encontró el entorno. Pon runtime.zip o la carpeta runtime junto a WinDroid.exe y vuelve a comprobar.",
            redetect: "Comprobar de nuevo",
            options_title: "Opciones",
            play: "Play Store",
            play_desc: "Activado por defecto, incluido en la imagen.",
            magisk: "Root con Magisk",
            magisk_desc: "Se configura en el laboratorio tras arrancar, un toque en Magisk.",
            lawnchair: "Instalar Lawnchair",
            lawnchair_desc: "Launcher de código abierto, se instala en el primer arranque.",
            theme: "Tema",
            theme_auto: "Auto",
            done_title: "Todo listo",
            done_body: "Pulsa Finalizar, inicia Android y las apps aparecerán.",
            back: "Atrás",
            next: "Siguiente",
            skip: "Omitir",
            finish: "Finalizar",
            language_title: "Elige idioma",
        },
        "fr" => ObStrings {
            welcome_title: "Bienvenue sur WinDroid",
            welcome_body: "Des apps Android sous Windows, chacune dans sa fenêtre, avec Play Store et root. Une minute de configuration.",
            runtime_title: "Environnement Android",
            runtime_found: "L'environnement est prêt.",
            runtime_deploying: "Configuration en cours (décompression de l'image système), quelques minutes la première fois.",
            runtime_missing: "Environnement introuvable. Placez runtime.zip ou le dossier runtime à côté de WinDroid.exe, puis revérifiez.",
            redetect: "Revérifier",
            options_title: "Options",
            play: "Play Store",
            play_desc: "Activé par défaut, inclus dans l'image.",
            magisk: "Root Magisk",
            magisk_desc: "À configurer dans le labo après le démarrage, un appui dans Magisk.",
            lawnchair: "Installer Lawnchair",
            lawnchair_desc: "Lanceur open source, installé au premier démarrage.",
            theme: "Thème",
            theme_auto: "Auto",
            done_title: "Tout est prêt",
            done_body: "Touchez Terminer, démarrez Android, les apps apparaîtront.",
            back: "Retour",
            next: "Suivant",
            skip: "Passer",
            finish: "Terminer",
            language_title: "Choisir la langue",
        },
        "pt" => ObStrings {
            welcome_title: "Bem-vindo ao WinDroid",
            welcome_body: "Apps Android no Windows, cada um na sua janela, com Play Store e root. Um minuto de configuração.",
            runtime_title: "Ambiente Android",
            runtime_found: "O ambiente está pronto.",
            runtime_deploying: "A configurar o ambiente (a descompactar a imagem do sistema), alguns minutos na primeira vez.",
            runtime_missing: "Ambiente não encontrado. Coloque runtime.zip ou a pasta runtime junto ao WinDroid.exe e verifique de novo.",
            redetect: "Verificar de novo",
            options_title: "Opções",
            play: "Play Store",
            play_desc: "Ativado por padrão, incluído na imagem.",
            magisk: "Root Magisk",
            magisk_desc: "Configurar no laboratório após arrancar, um toque no Magisk.",
            lawnchair: "Instalar o Lawnchair",
            lawnchair_desc: "Launcher open source, instalado no primeiro arranque.",
            theme: "Tema",
            theme_auto: "Auto",
            done_title: "Tudo pronto",
            done_body: "Toque em Concluir, inicie o Android e as apps aparecem.",
            back: "Voltar",
            next: "Seguinte",
            skip: "Ignorar",
            finish: "Concluir",
            language_title: "Escolher idioma",
        },
        "ru" => ObStrings {
            welcome_title: "Добро пожаловать в WinDroid",
            welcome_body: "Android-приложения в Windows, каждое в своём окне, с Play Store и root. Одна минута настройки.",
            runtime_title: "Среда Android",
            runtime_found: "Среда готова.",
            runtime_deploying: "Настройка среды (распаковка системного образа), первый раз займёт несколько минут.",
            runtime_missing: "Среда не найдена. Положите runtime.zip или папку runtime рядом с WinDroid.exe и проверьте снова.",
            redetect: "Проверить снова",
            options_title: "Параметры",
            play: "Play Store",
            play_desc: "Включён по умолчанию, входит в образ.",
            magisk: "Root Magisk",
            magisk_desc: "Настраивается в лаборатории после загрузки, одно нажатие в Magisk.",
            lawnchair: "Установить Lawnchair",
            lawnchair_desc: "Открытый лаунчер, устанавливается при первом запуске.",
            theme: "Тема",
            theme_auto: "Авто",
            done_title: "Всё готово",
            done_body: "Нажмите Готово, запустите Android — приложения появятся.",
            back: "Назад",
            next: "Далее",
            skip: "Пропустить",
            finish: "Готово",
            language_title: "Выберите язык",
        },
        "it" => ObStrings {
            welcome_title: "Benvenuto in WinDroid",
            welcome_body: "App Android su Windows, ognuna nella sua finestra, con Play Store e root. Un minuto di configurazione.",
            runtime_title: "Ambiente Android",
            runtime_found: "L'ambiente è pronto.",
            runtime_deploying: "Configurazione in corso (decompressione dell'immagine di sistema), alcuni minuti la prima volta.",
            runtime_missing: "Ambiente non trovato. Metti runtime.zip o la cartella runtime accanto a WinDroid.exe e ricontrolla.",
            redetect: "Ricontrolla",
            options_title: "Opzioni",
            play: "Play Store",
            play_desc: "Attivo di default, incluso nell'immagine.",
            magisk: "Root Magisk",
            magisk_desc: "Da configurare nel laboratorio dopo l'avvio, un tocco in Magisk.",
            lawnchair: "Installa Lawnchair",
            lawnchair_desc: "Launcher open source, installato al primo avvio.",
            theme: "Tema",
            theme_auto: "Auto",
            done_title: "Tutto pronto",
            done_body: "Tocca Fine, avvia Android e le app appariranno.",
            back: "Indietro",
            next: "Avanti",
            skip: "Salta",
            finish: "Fine",
            language_title: "Scegli la lingua",
        },
        _ => ObStrings {
            welcome_title: "Welcome to WinDroid",
            welcome_body: "Android apps on Windows, each in its own window, with Play Store and root built in. One minute of setup and you're in.",
            runtime_title: "Android runtime",
            runtime_found: "The runtime is ready to go.",
            runtime_deploying: "Setting up the runtime (unpacking and expanding the system image). The first time takes a few minutes — progress below.",
            runtime_missing: "No runtime found yet. Put runtime.zip or the runtime folder next to WinDroid.exe, then check again.",
            redetect: "Check again",
            options_title: "Options",
            play: "Play Store",
            play_desc: "On by default, included in the system image.",
            magisk: "Magisk root",
            magisk_desc: "Set up in the Lab after boot; one tap inside Magisk to confirm.",
            lawnchair: "Install Lawnchair",
            lawnchair_desc: "Open-source launcher, installed and set as default on first boot.",
            theme: "Theme",
            theme_auto: "Auto",
            done_title: "All set",
            done_body: "Hit Finish, start Android, and your apps will show up in the list.",
            back: "Back",
            next: "Next",
            skip: "Skip",
            finish: "Finish",
            language_title: "Choose your language",
        },
    }
}

const OB_LANGUAGES: [(&str, &str); 8] = [
    ("en", "English"),
    ("zh", "中文"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("pt", "Português"),
    ("ru", "Русский"),
    ("it", "Italiano"),
];

impl App {
    fn finish_onboarding(&mut self) {
        self.settings.onboarding_done = true;
        self.settings.save();
        self.push_log("引导完成".to_string());
        // Lawnchair first: fetch the APK now (silently), so first
        // boot only has to install + set default, never download.
        self.start_lawnchair_download();
    }

    fn onboarding_ui(&mut self, ctx: &egui::Context) {
        let pal = self.pal();
        let t = ob_strings(&self.settings.language);
        let screen = ctx.screen_rect();
        // Centered soft card, same CDS language as settings modal.
        let card_size = egui::Vec2::new(
            (screen.width() - 96.0).min(680.0),
            (screen.height() - 96.0).min(640.0),
        );
        let card = egui::Rect::from_center_size(screen.center(), card_size);
        egui::Area::new(egui::Id::new("onboarding"))
            .fixed_pos(card.left_top())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, _) = ui.allocate_exact_size(card_size, egui::Sense::hover());
                ui.painter().rect_filled(
                    rect.translate(egui::Vec2::new(0.0, 10.0)),
                    24,
                    egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
                );
                ui.painter().rect(
                    rect,
                    24,
                    pal.surface2,
                    egui::Stroke::new(1.0_f32, pal.border),
                    egui::StrokeKind::Inside,
                );
                let inner = rect.shrink2(egui::Vec2::new(44.0, 36.0));
                // Footer (dots + buttons) is pinned to the card
                // bottom; step content lives in a bounded scroll
                // area above it, so a long language list can never
                // overflow the card or slide under the buttons.
                let footer_y = inner.bottom() - 44.0;
                let content_rect = egui::Rect::from_min_max(
                    inner.left_top(),
                    egui::pos2(inner.right(), footer_y - 16.0),
                );
                let mut child = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                egui::ScrollArea::vertical()
                    .id_salt(("onboarding-scroll", self.ob_step))
                    .auto_shrink([false, false])
                    .show(&mut child, |ui| {
                // Logo + wordmark
                ui.horizontal(|ui| {
                    if let Some(logo) = &self.logo {
                        ui.add(egui::Image::new((logo.id(), egui::Vec2::splat(36.0))).corner_radius(10));
                    }
                    ui.add_space(8.0);
                    ui.label(egui::RichText::new("WinDroid").font(serif(24.0)).color(pal.text));
                });
                ui.add_space(22.0);
                match self.ob_step {
                    0 => {
                        ui.label(egui::RichText::new(t.language_title).font(serif(28.0)).color(pal.text));
                        ui.add_space(18.0);
                        for (code, name) in OB_LANGUAGES {
                            let selected = self.settings.language == code;
                            let (row, resp) = ui.allocate_exact_size(
                                egui::Vec2::new(ui.available_width(), 42.0),
                                egui::Sense::click(),
                            );
                            let fill = if selected { pal.control_hover } else { pal.surface2 };
                            ui.painter().rect(row, 14, fill, egui::Stroke::new(1.0_f32, if selected { pal.accent } else { pal.border }), egui::StrokeKind::Inside);
                            ui.painter().text(
                                egui::pos2(row.left() + 18.0, row.center().y),
                                egui::Align2::LEFT_CENTER,
                                name,
                                egui::FontId::proportional(15.0),
                                pal.text,
                            );
                            if selected {
                                ui.painter().circle_filled(
                                    egui::pos2(row.right() - 22.0, row.center().y),
                                    5.0,
                                    pal.accent,
                                );
                            }
                            if resp.clicked() {
                                self.settings.language = code.to_string();
                                self.settings.save();
                            }
                            ui.add_space(8.0);
                        }
                    }
                    1 => {
                        ui.label(egui::RichText::new(t.welcome_title).font(serif(30.0)).color(pal.text));
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new(t.welcome_body).size(15.0).color(pal.secondary));
                    }
                    2 => {
                        ui.label(egui::RichText::new(t.runtime_title).font(serif(28.0)).color(pal.text));
                        ui.add_space(14.0);
                        let body = match self.status {
                            Status::Deploying => t.runtime_deploying,
                            Status::NoRuntime => t.runtime_missing,
                            _ => t.runtime_found,
                        };
                        ui.label(egui::RichText::new(body).size(15.0).color(pal.secondary));
                        ui.add_space(16.0);
                        if self.status == Status::Deploying {
                            // Real deploy progress: last log lines.
                            for line in self.log.iter().rev().take(4).collect::<Vec<_>>().into_iter().rev() {
                                ui.label(egui::RichText::new(line).size(12.5).color(pal.muted));
                                ui.add_space(4.0);
                            }
                        } else if self.status == Status::NoRuntime {
                            if soft_button(ui, &pal, t.redetect).clicked() {
                                self.redetect();
                            }
                        }
                    }
                    3 => {
                        ui.label(egui::RichText::new(t.options_title).font(serif(28.0)).color(pal.text));
                        ui.add_space(10.0);
                        let mut changed = false;
                        setting_row(ui, &pal, t.play, Some(t.play_desc), |ui| {
                            if toggle_switch(ui, &pal, &mut self.settings.play_store).changed() {
                                changed = true;
                            }
                        });
                        setting_row(ui, &pal, t.magisk, Some(t.magisk_desc), |ui| {
                            if toggle_switch(ui, &pal, &mut self.settings.magisk).changed() {
                                changed = true;
                            }
                        });
                        let mut lawnchair_on = self.settings.install_lawnchair;
                        setting_row(ui, &pal, t.lawnchair, Some(t.lawnchair_desc), |ui| {
                            if toggle_switch(ui, &pal, &mut lawnchair_on).changed() {
                                changed = true;
                            }
                        });
                        if lawnchair_on != self.settings.install_lawnchair {
                            self.settings.install_lawnchair = lawnchair_on;
                            if lawnchair_on {
                                // Download during onboarding,
                                // before any boot.
                                self.start_lawnchair_download();
                            }
                        }
                        if self.settings.install_lawnchair
                            && !self.settings.lawnchair_done
                        {
                            if let Some(pct) = self.lawnchair_progress {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new(if pct >= 100 {
                                        "Lawnchair 已下载好，开机自动安装".to_string()
                                    } else {
                                        format!("正在下载 Lawnchair… {pct}%")
                                    })
                                    .size(12.5)
                                    .color(pal.muted),
                                );
                                ui.add_space(4.0);
                                ui.add(
                                    egui::ProgressBar::new(pct as f32 / 100.0)
                                        .desired_height(6.0)
                                        .corner_radius(3),
                                );
                                ui.add_space(8.0);
                            }
                        }
                        setting_row(ui, &pal, t.theme, None, |ui| {
                            let selected = if self.settings.theme_auto {
                                0
                            } else if self.settings.theme_dark {
                                2
                            } else {
                                1
                            };
                            if let Some(i) = segmented(ui, &pal, &[t.theme_auto, "暖阳", "深夜"], selected) {
                                match i {
                                    0 => self.settings.theme_auto = true,
                                    1 => {
                                        self.settings.theme_auto = false;
                                        self.settings.theme_dark = false;
                                    }
                                    _ => {
                                        self.settings.theme_auto = false;
                                        self.settings.theme_dark = true;
                                    }
                                }
                                changed = true;
                            }
                        });
                        if changed {
                            self.settings.save();
                            self.refresh_theme(ui.ctx(), true);
                        }
                    }
                    _ => {
                        ui.label(egui::RichText::new(t.done_title).font(serif(30.0)).color(pal.text));
                        ui.add_space(14.0);
                        ui.label(egui::RichText::new(t.done_body).size(15.0).color(pal.secondary));
                    }
                }
                    });
                // Footer: step dots left, Skip / Back / Next right.
                // Drawn with the parent ui (not the scroll child) so
                // it is never clipped by the content rect.
                for i in 0..5 {
                    let c = egui::pos2(inner.left() + 6.0 + i as f32 * 18.0, footer_y + 21.0);
                    ui.painter().circle_filled(
                        c,
                        if i == self.ob_step { 4.5 } else { 3.5 },
                        if i == self.ob_step { pal.accent } else { pal.border_strong },
                    );
                }
                let mut foot = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(egui::Rect::from_min_max(
                            egui::pos2(inner.left() + 110.0, footer_y),
                            inner.right_bottom(),
                        ))
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                if self.ob_step >= 4 {
                    if accent_button(&mut foot, &pal, t.finish).clicked() {
                        self.finish_onboarding();
                    }
                } else if accent_button(&mut foot, &pal, t.next).clicked() {
                    self.ob_step += 1;
                }
                foot.add_space(10.0);
                if self.ob_step > 0 && soft_button(&mut foot, &pal, t.back).clicked() {
                    self.ob_step -= 1;
                }
                foot.add_space(10.0);
                if soft_button(&mut foot, &pal, t.skip).clicked() {
                    self.finish_onboarding();
                }
            });
    }
}

// ---------- Fonts & theme ----------

fn install_fonts(ctx: &egui::Context) {
    // Body: embedded subset of Noto Sans SC (GB2312 + Latin) — egui's
    // default font has no Chinese glyphs and would render tofu boxes.
    // Headings: Cormorant Garamond (Latin) + Noto Serif SC subset
    // (Chinese), falling back to the sans for anything missing.
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "noto-sc".to_string(),
        egui::FontData::from_static(include_bytes!("../assets/font.ttf")).into(),
    );
    fonts.font_data.insert(
        "serif-latin".to_string(),
        egui::FontData::from_static(include_bytes!("../assets/serif-latin.ttf")).into(),
    );
    fonts.font_data.insert(
        "serif-sc".to_string(),
        egui::FontData::from_static(include_bytes!("../assets/serif-sc.ttf")).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .insert(0, "noto-sc".to_string());
    }
    fonts.families.insert(
        egui::FontFamily::Name("serif".into()),
        vec![
            "serif-latin".to_string(),
            "serif-sc".to_string(),
            "noto-sc".to_string(),
        ],
    );
    ctx.set_fonts(fonts);
}

fn apply_theme(ctx: &egui::Context, kind: ThemeKind) {
    let pal = kind.palette();
    let mut visuals = match kind {
        ThemeKind::Warm => egui::Visuals::light(),
        ThemeKind::Dark => egui::Visuals::dark(),
    };
    visuals.panel_fill = pal.surface0;
    // Popups (combo dropdown) are white CDS cards, not gray slabs.
    visuals.window_fill = pal.surface2;
    // TextEdit background.
    visuals.extreme_bg_color = pal.control;
    visuals.faint_bg_color = pal.surface2;
    visuals.code_bg_color = pal.surface2;
    // Every default widget inherits the CDS card language: surface
    // fill, hairline border, radius 14, no expansion. The critical
    // field is weak_bg_fill — Button/ComboBox/DragValue paint with
    // it, and egui's default (gray 230 light / 60 dark) is exactly
    // the flat gray slab Sayyid compared against Claude's cards.
    for widget in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.corner_radius = egui::CornerRadius::same(14);
        widget.bg_stroke = egui::Stroke::new(1.0_f32, pal.border);
        widget.fg_stroke = egui::Stroke::new(1.0_f32, pal.text);
        widget.expansion = 0.0;
    }
    visuals.widgets.noninteractive.bg_fill = pal.surface2;
    visuals.widgets.noninteractive.weak_bg_fill = pal.surface2;
    visuals.widgets.inactive.bg_fill = pal.control;
    visuals.widgets.inactive.weak_bg_fill = pal.control;
    visuals.widgets.hovered.bg_fill = pal.control_hover;
    visuals.widgets.hovered.weak_bg_fill = pal.control_hover;
    visuals.widgets.hovered.bg_stroke = egui::Stroke::new(1.0_f32, pal.border_strong);
    visuals.widgets.active.bg_fill = pal.control_hover;
    visuals.widgets.active.weak_bg_fill = pal.control_hover;
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0_f32, pal.border_strong);
    visuals.widgets.open.bg_fill = pal.control;
    visuals.widgets.open.weak_bg_fill = pal.control;
    visuals.widgets.open.bg_stroke = egui::Stroke::new(1.0_f32, pal.border_strong);
    visuals.selection.bg_fill = egui::Color32::from_rgba_unmultiplied(
        pal.accent.r(),
        pal.accent.g(),
        pal.accent.b(),
        56,
    );
    visuals.selection.stroke = egui::Stroke::new(1.0_f32, pal.accent);
    visuals.hyperlink_color = pal.accent;
    visuals.window_corner_radius = egui::CornerRadius::same(20);
    visuals.menu_corner_radius = egui::CornerRadius::same(16);
    visuals.window_stroke = egui::Stroke::new(1.0_f32, pal.border);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
    };
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [0, 6],
        blur: 20,
        spread: 0,
        color: egui::Color32::from_rgba_unmultiplied(0, 0, 0, pal.shadow_alpha),
    };
    ctx.set_visuals(visuals);
    ctx.style_mut(|style| {
        style.spacing.item_spacing = egui::Vec2::new(10.0, 8.0);
        style.spacing.button_padding = egui::Vec2::new(16.0, 8.0);
        style.spacing.interact_size.y = 38.0;
        style.spacing.menu_margin = egui::Margin::same(6);
        style.animation_time = 0.15;
    });
}

fn load_logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Some(ctx.load_texture("windroid-logo", color, egui::TextureOptions::LINEAR))
}

/// Window/taskbar/Alt-Tab icon: the W logo, not eframe's default "e".
/// Without this, Windows shows eframe's built-in icon on the taskbar
/// button and title bar even though the exe resource icon is correct.
fn window_icon() -> Option<Arc<egui::IconData>> {
    let img = image::load_from_memory(include_bytes!("../assets/logo.png")).ok()?;
    let rgba = image::imageops::resize(
        &img.to_rgba8(),
        256,
        256,
        image::imageops::FilterType::Lanczos3,
    );
    Some(Arc::new(egui::IconData {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
    }))
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("WinDroid")
        // Frameless: no Windows title bar (Sayyid's accent color made
        // it bright red). We draw our own CDS title bar instead.
        .with_decorations(false)
        .with_inner_size([1080.0, 740.0])
        .with_min_inner_size([860.0, 560.0]);
    if let Some(icon) = window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "WinDroid",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_icon_is_w_logo() {
        let icon = window_icon().expect("logo.png must decode");
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
        // Center pixel is the white W on dark background: mostly opaque,
        // and the image is not a solid block (the "e" default would still
        // pass size checks, so assert real contrast exists).
        let opaque = icon.rgba.chunks(4).filter(|p| p[3] > 200).count();
        assert!(opaque > 256 * 256 / 2);
        let bright = icon
            .rgba
            .chunks(4)
            .filter(|p| p[0] > 200 && p[1] > 200 && p[2] > 200)
            .count();
        assert!(bright > 1000, "white W strokes missing: {bright}");
    }

    #[test]
    fn theme_auto_by_hour() {
        assert_eq!(theme_kind(true, false, 7), ThemeKind::Warm);
        assert_eq!(theme_kind(true, false, 12), ThemeKind::Warm);
        assert_eq!(theme_kind(true, false, 18), ThemeKind::Warm);
        assert_eq!(theme_kind(true, false, 19), ThemeKind::Dark);
        assert_eq!(theme_kind(true, false, 23), ThemeKind::Dark);
        assert_eq!(theme_kind(true, false, 0), ThemeKind::Dark);
        assert_eq!(theme_kind(true, false, 6), ThemeKind::Dark);
        // Manual overrides the clock.
        assert_eq!(theme_kind(false, true, 12), ThemeKind::Dark);
        assert_eq!(theme_kind(false, false, 23), ThemeKind::Warm);
    }
}
