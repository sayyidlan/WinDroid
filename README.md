<div align="center">
  <img src="assets/logo.svg" alt="WinDroid logo" width="128" height="128">
  <h1>WinDroid</h1>
  <p><strong>Windows Subsystem for Android</strong><br>Like WSA — but with Play Store and root.</p>
  <p>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/WinDroid?label=Release&style=flat-square" alt="Release"></a>
    <img src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20%C2%B7%20x64-0078D6?style=flat-square" alt="Windows 10 · 11 · x64">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <img src="https://img.shields.io/badge/Rust-native-DEA584?style=flat-square" alt="Rust native">
  </p>
  <p><a href="README.zh-CN.md">中文</a> · <a href="https://windroid.us.ci/">Website</a></p>
</div>

Run Android apps on your Windows desktop, with Google Play, GPU acceleration, and root access built in. Microsoft killed WSA. This is the replacement, and it does what WSA never did.

**Current version: v1.0.0** — one single native app. No Electron, no webview, no Portable/Full variants: `WinDroid.exe` in `WinDroid-rust-win64.zip` (~5 MB) plus `runtime.zip` (~1.36 GB). Tested on a real PC (RTX 4060, i5-12450H, 24 GB RAM).

## Community
- [Discord](https://discord.gg/Qmt93kEBf) — chat, bug reports, feature requests
- [GitHub Issues](https://github.com/sayyidlan/WinDroid/issues) — bug reports and feature requests
- [Releases](https://github.com/sayyidlan/WinDroid/releases) — download the latest build

## Tutorial — up and running in minutes

There is only one version now. No split parts to join, no installer variants.

### 1. Download WinDroid
Download `WinDroid-rust-win64.zip` (~5 MB) and `runtime.zip` (~1.36 GB) from the [Releases](https://github.com/sayyidlan/WinDroid/releases) page (tag `v1.0.0`). Unzip `WinDroid.exe` into a folder of its own, e.g. `D:\WinDroid\`.

### 2. Add the runtime (or let the app download it)
WinDroid needs the Android runtime package (`runtime.zip`, ~1.36 GB, slim zstd build). Either:
- download `runtime.zip` yourself and drop it **in the same folder as `WinDroid.exe`** — it is detected, unpacked, and expanded automatically on first launch, or
- just run WinDroid without it — if no runtime is found, the app offers to download it for you, with progress and integrity checks.

### 3. Run it and follow the guide
Run `WinDroid.exe`. The first-run guide walks you through language selection, runtime setup, and options (Play Store, Magisk, Lawnchair launcher, theme). After that, click an app tile to open it, or drag an APK into the window to install it.

> **Uninstall ApkStart first.** WinDroid and ApkStart share the same runtime and file associations — the two conflict. Remove ApkStart before running WinDroid.

## Why
- WSA is discontinued, no Play Store, no root, no updates
- Existing Android emulators are heavy, slow, full of ads, or locked down
- Developers and power users want root, ADB, and real Android, not a walled garden

## Features
- **Written in Rust** — native code, no Electron. Starts fast, uses little memory
- **Google Play Store by default** — the Google Play x86_64 system image is the default, not AOSP; sign in and install apps like on a real phone. A Lab （实验室） switch flips back to plain AOSP
- **Magisk root** — one-click root with Magisk auto-patch (the Magisk app's Install → Select and Patch a File tap is still manual); the root toggle is reversible
- **Lawnchair launcher** (open source, Apache-2.0) — installed and set as the default home screen before Android is presented as ready, so you never land on Pixel Launcher first. Nova Launcher is proprietary and is NOT bundled
- **Real app library** — every launchable app including system apps, with real names and real icons extracted from the APKs; apps open inside WinDroid only, no shortcuts are synced to Windows
- **GPU acceleration** — host GPU rendering (verified on RTX 4060) with an automatic fallback chain if the screen stays black
- **Camera & audio** — virtual scene back camera, emulated front camera, sound out and microphone in
- **Shared folder** — two-way file sharing between Windows and Android
- **Max font size on by default** — Android font scale is set to maximum on every boot; toggle in Settings
- **15 languages** — including Arabic, Uyghur, and Kazakh (Arabic script) with full right-to-left layout
- **Two themes** — 暖阳 (warm light) and 深夜 (dark), auto-switching by time of day by default, manual override in Settings
- **First-run guide** — language selection first, then runtime setup and options, in the same design language as the app
- **Lab （实验室）** — experimental features: Google-environment switch, Magisk, and more
- **Clean exit** — emulator, qemu, and adb processes are all killed on exit; no flashing black boxes, no windows pinned on top
- **In-app manual** — detailed, multilingual, with troubleshooting for common errors

## How it works
WinDroid is a single native Rust application (egui/eframe UI, no Electron, no webview) driving Google's QEMU-based Android Emulator with an Android 14 (API 34) Google Play x86_64 system image, controlled over ADB. The runtime package (emulator + platform-tools + system image) sits next to the exe and is auto-detected; Android data lives in `%APPDATA%\windroid`.

WinDroid started as a fork of ApkStart (RoutineMiku/apkstart, MIT); the v1.0.0 rewrite is native Rust. The original MIT license is kept in `LICENSE`.

## Roadmap
- Per-app independent Windows windows — not in v1.0.0 yet; for now apps open inside the Android desktop window
- More Lab experiments
- Smaller runtime, faster first boot

## Build from source
```powershell
cargo build --release
```
Produces `target\release\WinDroid.exe`. Note: the binary font/logo assets under `assets/` are not all in git yet; the released exe embeds them.

## Disclaimer
Android is a trademark of Google LLC. This is an independent project and is not affiliated with Google or Microsoft.
