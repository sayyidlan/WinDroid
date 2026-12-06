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

## 2026-12-06 - v0.6.12 → v0.6.13: FULL bundled build (user asked: 把资源打包进包里)

Full record: `../windroid-app/BUILD_RESULT.md` (v0.6.13). Zip `WinDroid-v0.6.13-win64-full.zip` (1,781,316,760 bytes, SHA256 d2dd721f…3a2076) — emulator + platform-tools + AEHD + Google Play Android 14 image are INSIDE, first launch downloads nothing.

- **“adb 安装包下载不完整（7.8 MB）”真因找到：不是网络、不是杀毒软件。** Google 现在的 platform-tools zip 只有 8,188,601 字节，而 v0.6.12 把 `MIN_SIZE.adb` 抬到了 8 MiB（8,388,608），每个完整包都被误判。已改回 5 MB，完整性靠 zip 内容校验 + 落盘校验 + 执行探查。
- **完整版组装**：`build/fetch-runtime.js` 从 Google 官方源下载运行时；Linux 组装 Windows 运行时时，安装后的执行探查必然失败（Windows exe 在 Linux 上跑不起来），新增 `Provisioner verifyOnly`（只验文件不执行，仅组装时开）；system.img 2.9 GB 压成 system.img.xz（1.27 GB），vendor.img → .gz，userdata.img 换成预置 ext4 种子模板（官方 1MB 全零镜像会坏启动）。
- **主题看不见**：onboarding.css 写死的深色（#141516 底 + 变量文字）在浅色主题下深字压深底，全部改成主题变量；6 套主题在引导/主界面/设置里文字都可读。
- **国内镜像**：逐个 HEAD 验过——清华/阿里云/中科大/腾讯/163/华为云/北外对这些文件全是 404，国内 Android SDK 镜像已不可用，不写“首选镜像”的假话。做法：dl.google.com 永远排第一，7 个镜像站当候选（下载器 Range 探针自动跳过死的）；installAdb 和 Lawnchair 下载都走候选源；失败提示明说“国内到 Google 的网络不稳定，建议用完整版”，不再赖杀毒软件。
- 完整版 1.78 GB，首次启动仍需 1–2 分钟展开 system.img.xz（一次）。轻量版 v0.6.12（102 MB）保留。未推 GitHub。
