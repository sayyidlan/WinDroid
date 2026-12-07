<div align="center">
  <img src="assets/logo.svg" alt="WinDroid logo" width="128" height="128">
  <h1>WinDroid</h1>
  <p><strong>Windows Subsystem for Android</strong><br>Like WSA — but with Play Store and root.</p>
  <p>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/v/release/sayyidlan/WinDroid?label=Release&style=flat-square" alt="Release"></a>
    <a href="https://github.com/sayyidlan/WinDroid/releases"><img src="https://img.shields.io/github/downloads/sayyidlan/WinDroid/total?style=flat-square" alt="Downloads"></a>
    <img src="https://img.shields.io/badge/Windows-10%20%C2%B7%2011%20%C2%B7%20x64-0078D6?style=flat-square" alt="Windows 10 · 11 · x64">
    <img src="https://img.shields.io/badge/Android-14-3DDC84?style=flat-square" alt="Android 14">
    <a href="LICENSE"><img src="https://img.shields.io/badge/License-MIT-yellow?style=flat-square" alt="License: MIT"></a>
  </p>
  <p>
    <a href="https://windroid.us.ci/">Website</a> ·
    <a href="https://github.com/sayyidlan/WinDroid/releases">Download</a> ·
    <a href="https://discord.gg/Qmt93kEBf">Discord</a> ·
    <a href="README.zh-CN.md">简体中文</a>
  </p>
</div>

Run Android apps on your Windows desktop, with Google Play, GPU acceleration, and root access built in. Microsoft killed WSA. This is the replacement, and it does what WSA never did.

**Current version: v0.6.18** (2026-12-06). Tested on a real PC (RTX 4060, i5-12450H, 24 GB RAM).

## Download

| Build | Size | First launch |
|---|---|---|
| **Full** (recommended) | ~1.8 GB, split into parts | Downloads nothing — runtime included |
| **Light / Portable** | 113 MB | Downloads the ~1.5 GB runtime once, or reuses an existing runtime folder next to it |

Get both from the [Releases](https://github.com/sayyidlan/WinDroid/releases) page. The full zip is distributed as a GitHub Release, not in git (100 MB file limit). On a slow or unstable connection to Google (e.g. in mainland China), pick the Full build.

> Uninstall ApkStart first — the two conflict.

## Highlights

- **Google Play Store by default** — the Google Play x86_64 system image is the default, not AOSP (a Lab switch flips back to plain AOSP)
- **One-click root** — Magisk auto-patch of the stock ramdisk (one manual tap inside the Magisk app)
- **Real Windows windows** — Android apps run in individual Windows windows, with taskbar and Start menu integration
- **GPU acceleration with a fallback chain** — black screens are probed for real rendered frames and fall back through GPU backends automatically
- **32-bit ARM app handling** — if an app needs 32-bit ARM libs (e.g. WeChat), WinDroid says so and offers the Play Store 64-bit version
- **Full bundled build** — emulator + platform-tools + AEHD + Play Android 14 image inside; first launch downloads nothing
- **Shared clipboard, shared drives, drag and drop** — plus pause-when-idle that resumes in seconds
- **6 themes**, first-run onboarding wizard, separate Settings window, hardware-accelerated UI
- **Install errors explained inline** — the popup shows what the error code means, why it happened, and the exact fix

<details>
<summary>Full feature list by version</summary>

### v0.6.18
- **Max font size on by default** — Android font scale is set to 1.30 on every boot; toggle in Settings → Display → 最大字体

### v0.6.17
- **ADB auth fixed** — stale adb keys / snapshot state are fully wiped and re-created; the one-click fix verifies `adb devices` shows `device` before declaring success
- **Camera** — virtual scene back camera, emulated front camera, switchable in Settings → Performance
- **Audio both ways** — sound out and mic in; shared folder sync actually runs now (it was never started before)
- **Fullscreen** — F11 / Esc, works for the desktop window too

### v0.6.16
- **Kill all VM processes on exit** — emulator, qemu, adb, all gone; no more flashing black boxes or windows pinned on top
- **Resolution + DPI** — 6 presets (540×960 to 1440×2560), font scales with resolution; onboarding language picker (8 languages, default English)

### v0.6.15
- **Desktop tile** — the Android home screen is a first-class tile in the app library; the app list re-scans on every open so all installed apps show
- **Black-screen / crash capture** — the window is re-probed at +10s and +20s after launch; if the app died, the error dialog shows the first FATAL line from logcat and offers one-click software rendering
- **32-bit ARM apps** — if an app crashes because it needs 32-bit ARM libs (e.g. WeChat), the dialog says so and offers to open the Play Store 64-bit version

### v0.6.13
- **adb download bug fixed (v0.6.12–v0.6.13)** — the real platform-tools zip is only 7.8 MB; v0.6.12 wrongly required 8 MiB and rejected every complete download. Fixed to 5 MB with zip-content + on-disk + execution checks. Downloads now show the real reason instead of blaming antivirus
- **Theme picker in onboarding** — all 6 themes, applied live including the title bar; the v0.6.13 fix for invisible text in onboarding (hardcoded dark colours → theme variables)

### v0.6.11
- **Black-screen fix** — the emulator is now probed for real rendered frames at boot and at app launch; if the screen stays black it falls back through GPU backends (`host` → `angle_indirect` → `swangle` → `software` → `swiftshader`) and offers a one-click "switch to software rendering and restart". Duplicate app windows are fixed, and fallback boots no longer kill snapshots
- **Data dir migrated to `%APPDATA%\windroid`** (old `%APPDATA%\apkstart` is moved automatically on first launch of v0.6.11); download failures from a locked `adb.exe` (EBUSY) are retried after stopping the locking process, with a plain-Chinese error if it still fails

### Core (all versions)
- Android apps in individual Windows windows, with taskbar and Start menu integration
- **Google Play Store by default** — the Google Play x86_64 system image is the default, not AOSP; a Google-environment switch in the Lab section flips back to plain AOSP
- **Magisk auto-patch** — the app patches the stock ramdisk with the Magisk app and installs the patched ramdisk for one-click root (the Magisk app's Install → Select and Patch a File tap is still manual)
- **Lawnchair launcher** (open source, Apache-2.0) — one-click install from its official GitHub release, set as the default home screen. Nova Launcher is proprietary and is NOT bundled
- **6 themes** (Settings → Display): Pure Black (default), Pure White, Desert, Oasis, Geek, Auto (follows the OS)
- First-run onboarding wizard: welcome → theme picker → download the Android 14 runtime (~1.5 GB, once; skipped entirely in the full build) → Play Store / Magisk options → done
- Separate Settings window, auto-restart after settings that need it, hardware-accelerated UI
- **Install-error dialog with the fix inline** — when an install fails, the popup shows what the error code means, why it happened, and the exact steps, so you never have to look it up in the manual
- Shared clipboard, shared Windows drives (`WinDroidShared`), file drag and drop
- Pause the runtime when idle, resume in seconds
- **China-mirror fallback** — every domestic Android SDK mirror (Tsinghua, Aliyun, USTC, Tencent, 163, Huawei, BFSU) was verified dead (404), so `dl.google.com` stays first and the mirrors are opportunistic candidates the downloader probes automatically; failure text says plainly the China→Google network is unstable and suggests the full build

</details>

## Tutorial

### 1. Join the split parts back into the full build
The full build is over 2 GB, so it is uploaded to GitHub Releases as split parts (`*.part-00`, `*.part-01`, ...). Download all the parts into one folder, then join them:
```cmd
copy /b WinDroid-0.6.18-Full-Setup.exe.part-00+WinDroid-0.6.18-Full-Setup.exe.part-01 WinDroid-0.6.18-Full-Setup.exe
```
Run the joined `WinDroid-0.6.18-Full-Setup.exe` to install — the runtime is already inside, no download needed.

### 2. Add the runtime to the portable build (make it a full build)
The light portable build has no runtime inside. The runtime is uploaded separately as split parts. To turn the portable build into a full build that works offline:
1. Download the **Portable** build and the **runtime** parts (`runtime.zip.part-00`, `runtime.zip.part-01`, ...) from the [Releases](https://github.com/sayyidlan/WinDroid/releases) page
2. Join the runtime parts back into one file:
   ```cmd
   copy /b runtime.zip.part-00+runtime.zip.part-01 runtime.zip
   ```
3. Unzip `runtime.zip` — you get a `runtime` folder
4. Copy that `runtime` folder into the Portable folder's `resources\` folder, so it becomes `resources\runtime`
5. The Portable folder is now a full build — run `WinDroid.exe` from the Portable folder. No download happens on first launch.

### 3. Install from the Setup.exe (Inno Setup)
1. Download `WinDroid-0.6.18-Portable-Setup.exe` (light, needs the runtime) or `WinDroid-0.6.18-Full-Setup.exe` (includes the runtime)
2. Uninstall ApkStart first — the two conflict
3. Run the Setup.exe and follow the wizard. The Full installer works right after install with no extra download.

## Why
- WSA is discontinued, no Play Store, no root, no updates
- Existing Android emulators are heavy, slow, full of ads, or locked down
- Developers and power users want root, ADB, and real Android, not a walled garden

## How it works
- Short term: a fork of ApkStart 0.6.6 (RoutineMiku/apkstart, MIT) — an Electron shell around Google's QEMU Android Emulator, Android 14 API 34, ADB — with the defaults flipped (Play Store by default, Magisk auto-patch) and the UI, themes, onboarding, and error handling rebuilt. See `docs-architecture.md`.
- Long term (Route 2, clean rebuild): Hyper-V / WHPX + QEMU + AOSP x86_64 + self-built window bridge, no Microsoft WSA closed-source host.

## Roadmap
- Phase 1: Research - Waydroid, WSA, Anbox, QEMU, Hyper-V, GPU passthrough ✅
- Phase 2: Proof of concept - boot Android in a VM on Windows, get one app window on the desktop (via the ApkStart-based prototype) ✅
- Phase 3: Play Store, APK install, GPU acceleration ✅ (Play default, GPU fallback chain in v0.6.11)
- Phase 4: Root, Magisk modules, ADB root, app library (Magisk auto-patch ✅, modules in progress)

## Status
v0.6.18 is the current release (2026-12-06), tested on a real PC (RTX 4060, i5-12450H, 24 GB RAM). The app source in this repo is at v0.6.13 (`src/`, `package.json`); see `BUILD_RESULT.md` for the full build record.

## Build
Full bundled build: `node build/fetch-runtime.js build/runtime` then `node build/pack.js --full` (Windows; on Linux the build VM assembles it with `verifyOnly`). Lightweight portable: `node build/pack.js` (Windows), first launch downloads the ~1.5 GB runtime. The 1.78 GB full zip is released via GitHub Releases, never pushed to git.

## Community
- [Website](https://windroid.us.ci/) — downloads and tutorials
- [Discord](https://discord.gg/Qmt93kEBf) — chat, bug reports, feature requests
- [GitHub Issues](https://github.com/sayyidlan/WinDroid/issues) — bug reports and feature requests
- [Releases](https://github.com/sayyidlan/WinDroid/releases) — download the latest build

## Disclaimer
Android is a trademark of Google LLC. This is an independent project and is not affiliated with Google or Microsoft. WinDroid started as a fork of ApkStart (MIT, RoutineMiku/apkstart); the original MIT license is kept in `LICENSE`.
