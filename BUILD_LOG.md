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
