<div align="center">
  <img src="assets/logo.svg" alt="DroidNest logo" width="128" height="128">
  <h1>DroidNest</h1>
  <p><strong>Android with Play Store and root</strong><br>On Windows, Linux and macOS — like WSA, but with Play Store and root.</p>
  <p>
    <a href="https://github.com/sayyidlan/DroidNest/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/DroidNest?label=Release&style=flat-square" alt="Release"></a>
    <a href="https://github.com/sayyidlan/DroidNest/releases"><img src="https://img.shields.io/github/downloads/sayyidlan/DroidNest/total?style=flat-square" alt="Downloads"></a>
    <img src="https://img.shields.io/badge/Windows%20%C2%B7%20Linux%20%C2%B7%20macOS-0078D6?style=flat-square" alt="Windows · Linux · macOS">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <img src="https://img.shields.io/badge/Rust-native-DEA584?style=flat-square" alt="Rust native">
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow?style=flat-square" alt="License: MIT"></a>
  </p>
  <p>
    <a href="https://droidnest.us.ci/">Website</a> ·
    <a href="https://github.com/sayyidlan/DroidNest/releases">Download</a> ·
    <a href="CHANGELOG.md">Changelog</a> ·
    <a href="https://discord.gg/Qmt93kEBf">Discord</a>
  </p>
  <p>
    English · <a href="README.zh-CN.md">简体中文</a>
  </p>
</div>

DroidNest (formerly **WinDroid**, renamed because it is no longer Windows-only) runs **Android 14 with Google Play Store and Magisk root** on **Windows, Linux, and macOS**.

It ships as a single native Rust executable with no Electron or webview overhead. The UI is built with `egui`/`eframe` in a warm editorial theme (**暖阳** light / **深夜** dark, auto-switching by time of day).

## Download (v1.0.0)

Get the latest release from [GitHub Releases](https://github.com/sayyidlan/DroidNest/releases) (tag `v1.0.0`):

- **Windows (x86_64)**: `DroidNest.exe` + `runtime.zip` (~1.36 GB Android runtime, or download automatically on first launch)
- **Linux (x86_64 / amd64)**: `DroidNest_1.0.0_amd64.deb` (Debian/Ubuntu) or `DroidNest-v1.0.0-linux-x86_64.tar.gz`
- **macOS (Apple Silicon & Intel)**:
  - Universal: `DroidNest-1.0.0-macos-universal.zip` / `.tar.gz`
  - Apple Silicon (`arm64`): `DroidNest-1.0.0-macos-arm64.zip` / `.tar.gz`
  - Intel (`x86_64`): `DroidNest-1.0.0-macos-x86_64.zip` / `.tar.gz`

## Install

### Windows

**One-line install** — paste into PowerShell:

```powershell
irm https://droidnest.us.ci/install.ps1 | iex
```

**Manual**: uninstall ApkStart first if installed (it conflicts), place `runtime.zip` next to `DroidNest.exe` — or skip it and let the app download the runtime on first launch — then run `DroidNest.exe`.

### Linux

**Debian / Ubuntu (`.deb`)**:

```sh
sudo apt install ./DroidNest_1.0.0_amd64.deb
```

**Portable archive (`.tar.gz`)**:

```sh
tar -xzf DroidNest-v1.0.0-linux-x86_64.tar.gz
cd DroidNest-linux-x86_64 && ./install.sh   # or run ./DroidNest directly
```

Requirements:
- KVM read/write access to `/dev/kvm` (`sudo usermod -aG kvm $USER`, then log out and back in).
- OpenSSL 3 and an X11/Wayland + GL desktop (on Debian/Ubuntu: `libssl3 libgl1 libegl1 libxkbcommon0 libxkbcommon-x11-0 libwayland-client0 libx11-6`).

Because the Windows `runtime.zip` cannot run on Linux, on first launch DroidNest downloads Google's official emulator, platform-tools, and Android 14 Play system image (~1.9 GB, resumable, size- and SHA-256-verified) and assembles `runtime/` next to the binary. Settings and Android data live in `~/.config/droidnest`.

### macOS

Extract one of the prebuilt macOS archives (`universal`, `arm64`, or `x86_64`), or build from source using `scripts/build-macos.sh` (see `docs-macos-build.md` for signing details).

- Runtime download on first launch works the same as on Linux (selecting the `arm64` or `x86_64` system image for Apple Silicon or Intel respectively).
- Settings and Android data live in `~/Library/Application Support/DroidNest`.
- Unsigned builds require **right-click → Open** on first launch to pass Gatekeeper.

## Features

- **Native Rust binary**: Single executable, fast startup, no Electron or webview.
- **Play Store by default**: Android 14 Google Play image out of the box; a Lab toggle switches back to plain AOSP.
- **One-click Magisk root**: Automatic ramdisk patching with a reversible toggle.
- **App management**: Launchable app grid with real names and host-extracted APK icons, IME filtering, search, drag-and-drop APK installation (`adb install -r -t`), and automatic Lawnchair home setup.
- **Resumable native runtime setup**: Downloads, verifies (exact size + SHA-256), unpacks (`.zip`), and expands compressed images (`.zst`, `.xz`, `.gz`) with ext4 (`0xEF53`) verification and corruption recovery.
- **Graphics & hardware**: GPU acceleration (`host → angle_indirect → swangle → software`) with `SurfaceFlinger` verification and automatic fallback, camera & audio support, two-way shared folder (`DroidNestShared`), and fullscreen (`F11`).
- **UI & localization**: 暖阳 (light) and 深夜 (dark) themes with automatic time-of-day switching, first-run onboarding guide, built-in 12-section manual, and 15 UI languages with full RTL layout and Arabic shaping support.

## Runtime Discovery & Migration

DroidNest reuses the previous Electron build's runtime layout and Android data, so existing installs keep their apps, settings, and shared files (the first boot after migrating from WinDroid is cold because the snapshot is invalidated):

- **Same-folder runtime (preferred)**: Place `runtime.zip` or an unpacked `runtime/` (or `resources/runtime/`) folder next to the executable. Archives and compressed system images are unpacked and expanded automatically.
- **Fallback lookup order (Windows)**: Electron `settings.json` (`runtime.dir`), sibling `DroidNest*` folders' `resources\runtime`, then `%APPDATA%\DroidNest\runtime`.
- **Data & settings paths (Windows)**:
  - Shared AVD: `%APPDATA%\DroidNest\avd\droidnest.avd`
  - Settings: `%APPDATA%\DroidNest\rust-settings.json`
  - Emulator log: `%APPDATA%\DroidNest\emulator.log`

## Known Limits & Roadmap

- **Known limit**: Per-app independent windows are not included in `v1.0.0` — launched apps open inside the Android desktop window.
- **UI text shaping limit**: In `egui`, Bengali and Devanagari conjunct shaping (GSUB) is not applied (text remains readable with halant visible).
- **Roadmap**: Per-app independent windows (window embedding/attach).

See [CHANGELOG.md](CHANGELOG.md) for detailed release notes across versions (`v0.7.0` – `v1.0.0`).

## Build

Requires stable Rust (`rustup`). Because `xz2` compiles `liblzma` from bundled C sources, a C compiler for the target must be on `PATH`.

**Windows** (cross-compile from Linux with `mingw-w64` / `llvm-mingw`):

```sh
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu
# -> target/x86_64-pc-windows-gnu/release/DroidNest.exe
```

**Linux**:

```sh
scripts/build-linux.sh
# -> dist/DroidNest-v1.0.0-linux-x86_64.tar.gz
```

**macOS** (on macOS; see `docs-macos-build.md` for signing):

```sh
scripts/build-macos.sh
```

**Tests**:

```sh
cargo test
```

## Repository Layout

- `src/main.rs` — `egui` UI (sidebar, tiles, themes, onboarding, manual) and app state machine
- `src/platform.rs` — Per-OS paths, binary names, clock, file manager integration
- `src/runtime.rs` — Runtime discovery/deployment (including Google components on Linux/macOS), AVD & `config.ini`
- `src/download.rs` — Native resumable HTTP downloader with size/SHA-256 verification
- `src/emulator.rs` — Emulator arguments/environment, process launch, boot wait, GPU fallback
- `src/adb.rs` — `adb` wrapper (packages, launch, install, renderer check, font scale, `acore` recovery)
- `src/apkicon.rs` — Host-side APK binary `AndroidManifest.xml` / `resources.arsc` parser and adaptive icon compositor
- `src/lab.rs` — Lab features (Google Play/AOSP toggle, Magisk patching, shared folder, audio/camera/driver options)
- `src/i18n.rs`, `src/i18n/` — Localization strings, curated app names, and multilingual manual
- `src/rtl.rs` — Arabic presentation-form shaping and bidi reordering
- `src/winfix.rs` — Win32 topmost/bounds sweep (no-op on non-Windows)
- `src/procutil.rs` — Hidden process spawn, process-tree termination, exit sweep
- `src/userdata.rs` — Minimal ext4 seed provisioning
- `src/settings.rs` — Native settings and legacy Electron `settings.json` migration
- `src/applog.rs`, `src/assets_b64.rs` — Application logging and embedded asset helpers
- `assets/` — Logo, window icon, embedded subset fonts, Cormorant Garamond

## License

[MIT](LICENSE). Based on the WinDroid Electron build, itself a fork of ApkStart by RoutineMiku (MIT). Not affiliated with Microsoft or Google.
