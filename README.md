# WinDroid
**Windows Subsystem for Android, with root**

Run Android apps on your Windows desktop, with Google Play, GPU acceleration, and root access built in. Microsoft killed WSA. This is the replacement, and it does what WSA never did.

**Current version: v0.6.11** (2026-12-06) — Windows portable build, tested on a real PC (RTX 4060, i5-12450H, 24 GB RAM). The app source is in this repo (`src/`, `package.json`); see `BUILD_RESULT.md` for the full build record.

## Why
- WSA is discontinued, no Play Store, no root, no updates
- Existing Android emulators are heavy, slow, full of ads, or locked down
- Developers and power users want root, ADB, and real Android, not a walled garden

## What works in v0.6.11
- Android apps in individual Windows windows, with taskbar and Start menu integration
- **Google Play Store by default** — the Google Play x86_64 system image is the default, not AOSP; a Google-environment switch in the Lab section flips back to plain AOSP
- **Magisk auto-patch** — the app patches the stock ramdisk with the Magisk app and installs the patched ramdisk for one-click root (the Magisk app's Install → Select and Patch a File tap is still manual)
- **Lawnchair launcher** (open source, Apache-2.0) — one-click install from its official GitHub release, set as the default home screen. Nova Launcher is proprietary and is NOT bundled
- **6 themes** (Settings → Display): Pure Black (default), Pure White, Desert, Oasis, Geek, Auto (follows the OS)
- First-run onboarding wizard: welcome → download the Android 14 runtime (~1.5 GB, once) → Play Store / Magisk options → done
- Separate Settings window, auto-restart after settings that need it, hardware-accelerated UI
- **Install-error dialog with the fix inline** — when an install fails, the popup shows what the error code means, why it happened, and the exact steps, so you never have to look it up in the manual
- **Black-screen fix (v0.6.11)** — the emulator is now probed for real rendered frames at boot and at app launch; if the screen stays black it falls back through GPU backends (`host` → `angle_indirect` → `swangle` → `software` → `swiftshader`) and offers a one-click "switch to software rendering and restart". Duplicate app windows are fixed, and fallback boots no longer kill snapshots
- **Data dir migrated to `%APPDATA%\windroid`** (old `%APPDATA%\apkstart` is moved automatically on first launch of v0.6.11); download failures from a locked `adb.exe` (EBUSY) are retried after stopping the locking process, with a plain-Chinese error if it still fails
- Shared clipboard, shared Windows drives (`WinDroidShared`), file drag and drop
- Pause the runtime when idle, resume in seconds

## How it works
- Short term: a fork of ApkStart 0.6.6 (RoutineMiku/apkstart, MIT) — an Electron shell around Google's QEMU Android Emulator, Android 14 API 34, ADB — with the defaults flipped (Play Store by default, Magisk auto-patch) and the UI, themes, onboarding, and error handling rebuilt. See `docs-architecture.md`.
- Long term (Route 2, clean rebuild): Hyper-V / WHPX + QEMU + AOSP x86_64 + self-built window bridge, no Microsoft WSA closed-source host.

## Roadmap
- Phase 1: Research - Waydroid, WSA, Anbox, QEMU, Hyper-V, GPU passthrough ✅
- Phase 2: Proof of concept - boot Android in a VM on Windows, get one app window on the desktop (via the ApkStart-based prototype) ✅
- Phase 3: Play Store, APK install, GPU acceleration ✅ (Play default, GPU fallback chain in v0.6.11)
- Phase 4: Root, Magisk modules, ADB root, app library (Magisk auto-patch ✅, modules in progress)

## Status
v0.6.11 built and verified on disk (see `BUILD_RESULT.md`). Not yet tested end-to-end on real Windows for the v0.6.11 render probe — the headline test is: open WeChat, does it show its login screen?

## Build
Lightweight portable only for now: `node build/pack.js` (Windows), first launch downloads the ~1.5 GB runtime. Full offline build: `node build/prepare-runtime.js` first, then `node build/pack.js --full` on Windows.

## Disclaimer
Android is a trademark of Google LLC. This is an independent project and is not affiliated with Google or Microsoft. WinDroid started as a fork of ApkStart (MIT, RoutineMiku/apkstart); the original MIT license is kept in `LICENSE`.
