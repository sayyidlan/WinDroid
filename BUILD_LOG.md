# WinDroid build log

## 2026-12-06 - Start, fork ApkStart

Cloned ApkStart 0.6.6 (RoutineMiku/apkstart, MIT) to `../apkstart-reference/` for study only, not in this repo.

Findings:
- ApkStart is an Electron shell around Google's QEMU Android Emulator, Android 14 API 34, ADB.
- Double-click APK, per-app windows, Desktop + Start menu shortcuts, QEMU user-mode NAT, pre-warm + Quickboot.
- Play Store is NOT default: base image is AOSP, Google Play x86_64 image is an optional ARM-compatibility switch.
- Magisk already exists in `src/core/magisk.js`, but only as user-supplied patched ramdisk (`-ramdisk <file>`), never downloaded or patched automatically.

## WinDroid's first two code tasks (vs ApkStart)
1. Play Store by default: default system image = Google Play x86_64, not AOSP. See `src/play-image.js`.
2. Magisk one-click: auto-patch ramdisk with the Magisk app instead of asking the user to supply a patched ramdisk file. See `src/magisk-auto.js`.

## Architecture decision (Route 2, clean rebuild)
No Microsoft WSA closed-source host. Long term: Hyper-V / WHPX + QEMU + AOSP x86_64 + self-built window bridge.
Short term prototype: fork ApkStart's Electron + QEMU shell, flip the two defaults above, test on RTX 4060 (NVIDIA GPU is the open question - ApkStart 0.6.4 GPU acceleration is listed for AMD/Intel only).

## 2026-12-06 - v0.6.7 → v0.6.11: Linear UI, onboarding, themes, Magisk auto-patch, black-screen fix

Full record: `../windroid-app/BUILD_RESULT.md` (v0.6.11). Portable zips v0.6.6–v0.6.11 were built and tested on the user's RTX 4060 PC; each version fixed what he found in the previous one.

- v0.6.7: Play Store default (compatImage flip), Magisk launch-arg wiring, renamed to WinDroid.
- v0.6.8: Linear-style dark UI, new flat "W" logo, first-run onboarding wizard, full rebrand sweep (168× "ApkStart" in src/locales).
- v0.6.9: hardware-accelerated UI (was software-rendered), sidebar layout, 6 themes, clickable "需要部署" badge, Lawnchair launcher (open source; Nova is proprietary, not bundled), Google-environment switch in Lab, Magisk auto-patch orchestrator, manual rewritten in plain beginner-friendly language.
- v0.6.10: Settings as a real separate window, auto-restart, install-error dialog with the manual fix inline per error code, AVD renamed apkstart → windroid, WeChat crash traced to missing 32-bit ARM libs in the Play image.
- v0.6.11: render probe (real screencap sampling at boot + app launch) with GPU fallback chain host → angle_indirect → swangle → software → swiftshader and a one-click "switch to software rendering" fix; duplicate app windows fixed (detached-window serialisation); fallback boots no longer disable snapshots; download EBUSY retry (stop locking adb/emulator first, plain-Chinese error); data dir migrated %APPDATA%\apkstart → %APPDATA%\windroid with display-path rewriting so no apkstart path ever shows in the UI.

Known limits: exe icon still Electron default (rcedit can't run on Linux); Magisk still needs one manual tap in the Magisk app; lightweight build only (~1.5 GB runtime download on first launch); no WinDroid release exists yet, so in-app updates find nothing.
