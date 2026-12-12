# Changelog

All notable changes to DroidNest (formerly WinDroid) are documented in this file.

## v1.0.0

### Highlights & UI Polish (2026-12-12)

- **Log hidden by default**: Errors surface via status pill and cards instead of keeping the log panel open.
- **ComboBox gray-slab root cause fixed**: `set_visuals` previously wrote only the currently resolved (system) theme slot, causing `egui` to fall back to default gray (`230`) visuals for dropdowns. Visuals are now written to both Light and Dark slots and the theme preference is pinned.
- **Detailed manual restored**: 12 sections adapted to current features in the CDS design language (soft cards, serif headings), translated across all supported languages.
- **Complete UI translation**: Every user-visible string follows the selected language (sidebar, apps, settings, onboarding, dialogs, and theme names 暖阳/深夜). A language picker is also available in **Settings → Display**.
- **15 languages + RTL support**: Added Uyghur, Bengali, Hindi, Malay, Kazakh (Cyrillic and Arabic-script), and Arabic, with embedded Noto subsets (Arabic/Bengali/Devanagari/Latin-Cyrillic, OFL). Arabic-script text is pre-shaped (presentation forms + lam-alef) and bidi-reordered in `src/rtl.rs`, and the layout mirrors fully (right-hand sidebar, right-aligned text, mirrored settings/onboarding/title bar). Known limit: Bengali/Devanagari conjunct shaping (GSUB) is not applied by `egui` (text remains readable with halant visible).
- **Native runtime download**: When no runtime is found, a download button is shown on the Apps page, onboarding, and Settings with progress percentage, speed, and size. Downloads are resumable (`.part` + HTTP `Range`), run natively without external scripts, and automatically unpack/expand next to the executable. The release URL is configurable in **Settings → Runtime & environment** (default queries the GitHub Release API for `runtime.zip` or split `runtime.zip.part-*` assets).
- **Strict package & image verification**: Every download part is verified against exact size and SHA-256 from the release API; archive integrity is checked before unpacking; unpacked entries are size-checked; expanded images are verified as ext4 (magic `0xEF53`) before being marked ready; partial/corrupt states are detected on launch and offered repair instead of crash-looping.
- **`.zst` image expansion**: Added pure-Rust `ruzstd` expansion alongside `.xz` and `.gz` for slim runtime packages (`system.img.zst` / `vendor.img.zst`).

### Apps, Onboarding & Window Behavior

- **Real app icons extracted from APKs**: Instead of grepping APK listings for `ic_launcher` (which obfuscated APKs lack), each APK is pulled and its binary `AndroidManifest.xml` and `resources.arsc` are parsed host-side to resolve and composite adaptive/standard icons.
- **Cleaned app names & IME filtering**: Curated known-name table overrides raw `dumpsys` labels (e.g. 文件, Google, Chrome, 通讯录, YouTube Music); long names shrink rather than truncating with `…`. IME packages are filtered out even if they expose a launcher entry.
- **Lawnchair auto-default**: If Lawnchair is installed but not set as the default home (e.g. after a data reset), it is automatically set as default on refresh so it stays pinned.
- **Settings modal dim stacking fixed**: The dim layer now uses a lower `egui` order than the modal card so repeated opens never raise the dim above the card; clicking Settings while open closes it.
- **First-run onboarding guide**: Shown on first run (skipped for returning users who already have settings and a runtime; Skip available on every step). Includes language selection (English default; 中文/Deutsch/Español/Français/Português/Русский/Italiano), welcome, same-folder runtime deployment/detection, options (Play Store on by default, Magisk, Lawnchair install, 暖阳/深夜/auto theme), and completion. Can be replayed from **Settings → Display → 重新运行引导**.
- **Bounded onboarding layout**: Step content lives inside a bounded scroll area with a pinned footer (step dots + Skip/Back/Next) so long language lists never overflow the card.
- **No console window popups**: Replaced PowerShell `Invoke-WebRequest` with native HTTP (`ureq` + Windows SChannel) with UI progress reporting. All remaining subprocesses (`adb`, `emulator`, `taskkill`, PowerShell CIM queries) use `hidden_command` (`CREATE_NO_WINDOW`).
- **Lawnchair first, then boot**: Lawnchair APK is pre-downloaded silently during onboarding/startup, and Android is only marked ready after Lawnchair is installed and set as default home (failures log and continue without blocking boot).
- **Removed `"Rust 版"` branding**: Sidebar footer now displays the version number directly.
- **Non-intrusive emulator window handling**: Removed automatic push-behind/counter-raise enforcement. The 300 ms sweep only clears `WS_EX_TOPMOST` when set and clamps the emulator window inside the monitor work area if partially off-screen, alongside the optional **Start emulator window minimized** setting.

## v0.7.4

- **Settings controls styled as cards**: Overrode `egui`'s `weak_bg_fill` so buttons, `ComboBox`, and `DragValue` inherit the CDS card theme (white surface in 暖阳 / dark surface in 深夜, hairline border, radius 14) instead of default gray slabs; styled combo popups and search inputs.
- **Removed black window border**: Replaced full-edge panel strokes with single hairlines, matched `eframe`'s clear color to the theme surface, and set DWM border/caption color via `DwmSetWindowAttribute`.
- **Continuous emulator window sweep**: Matched emulator windows by title or process name under the runtime directory, cleared `WS_EX_TOPMOST` every 300 ms, clamped position to the work area, and added the **Start emulator window minimized** option in **Settings → Runtime & environment**.
- **Full app list with real names & icons**: Queried `MAIN`/`LAUNCHER` activities (including system apps), cached labels from `dumpsys package packages` in `%APPDATA%\DroidNest\app-labels.json`, extracted icons on-device into `%APPDATA%\DroidNest\icon-cache`, and pinned the active default HOME launcher as the first tile.
- **`acore` crash-loop auto-fix**: If `logcat` reports repeated `android.process.acore` crashes after boot, DroidNest clears the system contacts provider (and telephony if needed) once per boot without touching user app data.

## v0.7.3

- **Window icon fixed**: Set the 256×256 RGBA window/viewport icon from `assets/logo.png` for the taskbar, title bar, and Alt-Tab.
- **Frameless custom title bar**: Replaced the native Windows title bar with a 40 px CDS title bar featuring the logo + serif wordmark, minimize/maximize/close controls, drag-to-move, double-click-to-maximize, and 6 px resize edges.
- **Soft rounded UI & Settings modal**: Applied rounded card styling (~20 px radius) and a Claude-Desktop-style settings modal (24 px card, left navigation column with search box, right-aligned controls, Esc/backdrop dismiss).
- **UI rebuilt on CDS design tokens**: Adopted the light surface ladder (`#f9f9f7 → #fcfcfb → #ffffff`) for 暖阳, dark surface ladder (`#0b0b0b → #151515 → #1a1a19 → #20201f`) for 深夜, clay accent `#d97757` / `#c6613f`, radius scale, segmented controls, status dot, and subtle press/hover transitions (following the MIT-licensed [open-claude-ui](https://github.com/Caho1/open-claude-ui) CDS token documentation; values only, no code vendored).
- **Improved emulator window placement**: Matched owning processes (`emulator.exe` / `qemu-system-*.exe`), cleared topmost with `SWP_NOACTIVATE`, and positioned the window inside the monitor work area on initial appearance with diagnostic logging.

## v0.7.2

- **App list & background refresh fixes**: Requested UI repaints from background threads, added ~16 s retry logic when `PackageManager` is not yet ready, surfaced `adb` errors in the log panel, and added a 1 s heartbeat while running.
- **Initial Win32 topmost sweep**: Added user32 FFI sweep to clear `WS_EX_TOPMOST` on emulator windows and return focus once boot completes.
- **Same-folder runtime auto-deploy**: Unpacks `runtime.zip` next to the executable and expands compressed system images natively (`liblzma` for `.xz`, `flate2` for `.gz`).
- **GPU software-fallback detection**: Reads actual renderer via `dumpsys SurfaceFlinger` and `emuglConfig_init` logs; advances the fallback chain (`host → angle_indirect → swangle → software`) if hardware mode silently falls back to software, and invalidates snapshots saved under another GPU mode.
- **New egui UI**: Left sidebar (Apps / Install APK / Settings / Manual), pinned desktop tile, search, status pill, collapsible log panel, 暖阳/深夜 auto-switching themes, and serif display headings (`Cormorant Garamond` + `Noto Serif SC` subset).

## v0.7.0 / v0.7.1

- **Core emulator lifecycle**: Start/stop Android runtime (`-avd droidnest`, `-no-boot-anim`, `ADB_VENDOR_KEYS` / `ANDROID_SDK_HOME` auto-key generation, `sys.boot_completed` wait, GPU fallback chain).
- **AVD & storage preparation**: `config.ini` provisioning, ext4 `userdata` seed resizing via `qemu-img`/`resize2fs`, and snapshot invalidation on resolution/GPU/memory changes.
- **App management & settings**: App search, activity launch (`cmd package resolve-activity` + `am start`), APK install via picker or drag-and-drop (`adb install -r -t`), resolution presets, font scale toggle (`1.30`), and memory/CPU core settings.
- **Clean shutdown & diagnostics**: Graceful `adb emu kill`, process-tree termination scoped strictly to bundled emulator/qemu/`adb` processes, and emulator log tail capture to `%APPDATA%\DroidNest\emulator.log`.
