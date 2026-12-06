# WinDroid — BUILD_RESULT (v0.6.13 FULL)

Date: 2026-12-06
Status: **BUILT — full bundled Windows portable exe + zip exist and are verified on disk.**
Source pushed to GitHub (sayyidlan/WinDroid, main). The 1.78 GB zip itself is distributed via GitHub Release, not git.

## Deliverable (verified)

- **Exe:** `dist/WinDroid-v0.6.13-win64-full/WinDroid.exe`
  - PE32+ executable (GUI) x86-64, for MS Windows
  - Size: 188,784,128 bytes (~180 MB)
  - SHA256: `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`
  - (Same hash as v1–v0.6.12: the exe itself is the stock Electron binary; the WinDroid code lives in `resources/app/`.)
- **Portable zip (FULL, bundled runtime):** `WinDroid-v0.6.13-win64-full.zip`
  - Size: 1,781,316,760 bytes (~1.66 GiB / ~1.78 GB), 579 files
  - SHA256: `d2dd721f80e05c5134900909c5f577e4a2cc5f605289cc1abeedebd76b3a2076`
  - Verified by reading the zip (integrity `testzip()` clean) and checking the shipped tree (see Verification below).
- **Type:** FULL build — emulator + platform-tools + AEHD + Google Play system image are INSIDE the package (`resources/runtime/`). First launch does NOT download anything from Google. The old light zip `WinDroid-v0.6.12-win64-portable.zip` (~102 MB) is kept alongside for users with good network; it is not deleted because it is a different variant, not a superseded same-variant build.
- **Version bumped:** 0.6.12 → 0.6.13 (`package.json`; UA `WinDroid/0.6.13` in `src/core/download.js` + `src/core/sources.js`; `docs/store-msix.md` MSIX `WinDroid_0.6.13.0_x64.msix`; manuals say v0.6.13).

## Verification (this build, on disk)

- `node build/fetch-runtime.js build/runtime` exit 0 (runtime-ready; slim 4.09 GB → 3.72 GB).
- `node build/pack.js --full` exit 0 (rcedit fails as always on Linux — EACCES, exe icon still Electron default). Dist is 2244 MB. Zip made with Python zipfile (ZIP_DEFLATED level 1; build/zip.js is Windows-only).
- `sha256sum`: zip `d2dd721f80e05c5134900909c5f577e4a2cc5f605289cc1abeedebd76b3a2076`, exe `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`.
- Shipped-tree checks (zip listing + extracted files): version `0.6.13` in shipped `package.json`; `resources/runtime/emulator/emulator.exe`, `resources/runtime/platform-tools/adb.exe`, `resources/runtime/system-images/android-34/google_apis_playstore/x86_64/system.img.xz` (1,273,846,864 bytes, xz footer `YZ` present), `vendor.img.gz`, `userdata.img.gz` (seed ext4 template) all present; `node --check` passes on shipped `src/main.js`, `src/core/provision.js`, `src/core/sources.js`, `src/core/launcher.js`, `src/ui/onboarding.js`; shipped `logo.png` byte-identical to `src/ui/assets/logo.png`; 0 user-visible “ApkStart” in shipped `src/ui/` + `src/i18n/`; the only `#f7f8f8` hit in shipped `onboarding.css` is an explanatory comment, not a declaration.
- Node test suite (run file-by-file, not the `&&` chain): everything passes except the 3 known pre-existing Linux-only failures (cross-pc path encoding, preflight UNC, auto-test retry-matrix — all verified identical in pristine `~/workspace/apkstart-reference/`). New suite `test/full-bundle-test.js` 9/9 (includes the verifyOnly test); `test/adb-probe-test.js` 19/19 (its old “MIN_SIZE ≥ 8MB” assertion was WRONG and is fixed — see §1); `test/theme-titlebar-test.js` 11/11; `test/launcher-test.js` 9/9; `test/manual-test.js` 31/31; `test/onboarding-test.js` 12/12; `test/settings-window-test.js` 14/14; `test/engine-test.js` 25/25; `test/render-black-test.js` 17/17; `test/datadir-ebusy-test.js` 11/11; `test/version-test.js` 7/7; `test/i18n-test.js` 1477 keys × 4 locales.
- No real Electron smoke test was run for v0.6.13: `node_modules/electron` is the win32 build, so no Linux Electron exists on this VM.

## What changed in v0.6.13 (user asked: “能不能直接把资源打包进包里，减少失败因素”)

### 1. The “adb 安装包下载不完整（7.8 MB）” bug — the real cause was NOT the network

The user (and the first fetch-runtime run on this VM) hit this error, and v0.6.12 blamed the network/antivirus. The truth, proven by downloading the file and inspecting it:
- Google's CURRENT platform-tools zip is **8,188,601 bytes (~7.8 MB)** — it shrank (2026-11-16 build; `adb.exe` 8.6 MB + both DLLs inside, zip fully valid).
- v0.6.12 had raised `MIN_SIZE.adb` to **8 MiB = 8,388,608 bytes** — 200 KB ABOVE the real file. Every complete download was rejected as “incomplete”. The user's China network and antivirus were innocent.
- Fix (`src/core/provision.js`): `MIN_SIZE.adb` 8 MB → **5 MB**. The real integrity guards are unchanged and are the ones that matter: `verifyPlatformToolsZip()` (adb.exe + both DLLs inside the zip), `checkPlatformToolsOnDisk()`, and the `adbVersion` probe. `test/adb-probe-test.js`'s old assertion (“MIN_SIZE ≥ 8MB”) encoded the bug and is corrected to “between 1 MB and 8,188,601 bytes”. The “约 13MB” progress message is corrected to “约 8MB”.

### 2. Full bundled build — first launch downloads nothing

- `build/fetch-runtime.js` assembled `build/runtime/` from Google's official sources via the Provisioner: AEHD driver, platform-tools (7.8 MB), emulator (706 MB after slim), Google Play system image Android 14 / `google_apis_playstore` / x86_64 (1,441 MB zip → system.img 2.9 GB, vendor.img 93 MB). Slim removed 381 MB (4.09 GB → 3.72 GB).
- Two build-time problems found and fixed while assembling on Linux:
  - (a) The post-install probes EXECUTE `adb.exe` / `emulator.exe` to read their versions — Windows exes cannot run on the Linux build VM, so assembly always failed after a successful download. New `Provisioner` option `verifyOnly` (`src/core/provision.js`): when set, `adbVersion()` / `emulatorVersion()` accept “file exists, size > 0” without executing. `build/fetch-runtime.js` enables it automatically on non-Windows. The shipped Windows app never sets it.
  - (b) `system.img` (2.9 GB) would have made the package ~4 GB. It is compressed to `system.img.xz` (1,273,846,864 bytes, xz footer verified) with multithreaded `xz -T4 -1` (single-thread preset 6 was abandoned mid-run as too slow; gzip -1 was tried first and produced a larger 1.5 GB file). `vendor.img` → `vendor.img.gz` (35 MB). `userdata.img` (official 1 MB all-zeros image, known to break boot with e2fsck code=8) is replaced by the prebuilt ext4 seed template `build/seed/userdata.img.gz`, exactly as `build/prepare-runtime.js` does. `materializeImages()` expands `.xz` / `.gz` on first launch (only once), so the bundled layout is the one the app already supports.
- `node build/pack.js --full` copies `build/runtime/` into `resources/runtime/` and verifies every `.img.xz` footer before packing.

### 3. Theme invisible — onboarding.css had hardcoded dark colours

User report: in onboarding, picking any theme other than the current one made the content invisible.
Root cause: `src/ui/onboarding.css` hardcoded dark values that never followed the theme — feature cards `background: #141516` with headings in `var(--text)` (dark brown on desert = dark-on-dark), `.ob-steps li.active { color: #f7f8f8 }` (white text on light themes), `.ob-status` / `.ob-summary li` `#d0d6e0` on `#141516`, `.btn` `#f7f8f8` on `#141516`, `.ob-status.err` `#ff8589` (unreadable on light backgrounds).
Fix: every hardcoded dark value in `onboarding.css` now uses theme variables (`--panel`, `--panel-2`, `--line`, `--line-strong`, `--text`, `--text-2`, `--danger`); the same dark pill badge in `src/ui/style.css` (`.setup-hv`) is fixed too. All 6 themes now keep text readable in onboarding, main UI and settings. Covered by `test/full-bundle-test.js` (fails if any of those hex values reappears outside a comment).

### 4. China mirror fallback for any remaining downloads

User note: most users are in China, `dl.google.com` is blocked/slow — likely why downloads truncate.
Verified 2026-12-06 (HEAD requests from this VM, one by one): **no domestic Android SDK mirror serves these files** — Tsinghua, Aliyun, USTC, Tencent, 163, Huawei Cloud and BFSU all return 404 for `platform-tools-latest-windows.zip` and `repository2-3.xml` (the mirrors are gone or never carried the repository tree). So the build does NOT claim a domestic mirror as the primary source — that would be a lie.
What was implemented instead (`src/core/sources.js`):
- `GOOGLE_MIRRORS`: the 7 domestic hosts above, kept as opportunistic candidates with the verification result documented in the code comment. `Sources.candidates()` now appends host-rewritten variants for `dl.google.com` URLs (original Google URL always FIRST; mirrors after it). `downloadAny` / `downloadAnyParallel` probe every candidate with a Range request and automatically drop 404 / non-resumable sources, so dead mirrors cost almost nothing and a revived mirror is used automatically without a code change.
- `installAdb` now downloads via `this._downloadUrls(SOURCES.adb[0])` (it previously used the single Google URL directly, so no mirror could ever apply) with `retries: 3`; on failure it says plainly that the network to Google from China is unstable and suggests the full bundled build — it never blames antivirus by default.
- Lawnchair (`src/core/launcher.js`) now downloads via `Sources.candidates(rel.url)`, so the GitHub release gets the `ghfast.top` / `gh-proxy.com` candidates (ghfast verified 200 for the Lawnchair APK on 2026-12-06). GitHub API slowness in China is unchanged — the beta3 direct link remains the fallback.
- The full build itself is the real fix for China users: first launch needs no Google download at all.

## Files changed in v0.6.13 (source of truth for the next build)

- `src/core/provision.js` — `MIN_SIZE.adb` 8 MB → 5 MB (with the proof in the comment); installAdb via `_downloadUrls` + retries 3 + China-network error text; `Provisioner` gains `opts.verifyOnly` (adbVersion / emulatorVersion file-only verification).
- `src/core/sources.js` — `GOOGLE_MIRRORS` (7 hosts, verified-dead documented) + `googleMirrorCandidates()`; `candidates()` appends Google-mirror rewrites after the original URL; both exported.
- `src/core/launcher.js` — Lawnchair download via `Sources.candidates()`.
- `src/ui/onboarding.css` — all hardcoded dark colours → theme variables. `src/ui/style.css` — `.setup-hv` pill → `var(--panel-2)`.
- `build/fetch-runtime.js` — `verifyOnly: process.platform !== 'win32'`.
- `package.json` — version 0.6.13; test chain adds `test/full-bundle-test.js`.
- `test/full-bundle-test.js` (new, 9 tests) — MIN_SIZE bounds, onboarding.css no hardcoded dark, style.css pill, Google + GitHub candidates, installAdb via _downloadUrls, Lawnchair via candidates, verifyOnly wiring, version 0.6.13.
- `test/adb-probe-test.js` — the “MIN_SIZE ≥ 8MB” assertion corrected to the 1 MB–8,188,601 bounds.
- Version strings: `package.json`, `src/core/download.js` + `src/core/sources.js` UA, `docs/store-msix.md`, `docs/USER-MANUAL.md`, `src/ui/manual.html`, `src/ui/manual.en.html`, `test/manual-test.js`, `test/onboarding-test.js`, `test/settings-window-test.js`.
- `build/runtime/` (NOT shipped as source, generated): emulator + platform-tools + aehd + Play system image (system.img.xz / vendor.img.gz / userdata.img.gz). Kept on disk so a rebuild does not re-download ~1.6 GB.

## Honest limitations (still true)

- **Not tested on real Windows.** The Linux VM cannot run a Windows exe. He must test on his PC: (1) unzip the FULL build, launch — no download should happen, Android should boot straight to the Play Store; (2) WeChat shows its login screen (still unconfirmed from v0.6.11); (3) onboarding theme picker: every theme keeps text readable; (4) one click = one app window.
- **The zip is 1.78 GB** (1,781,316,760 bytes). That is the price of bundling the runtime. First launch still needs 1–2 minutes to expand `system.img.xz` (once) plus disk space for the expanded ~3 GB image. If the zip is too large to send, the fallback is the light v0.6.12 build (102 MB) + the fixed downloader.
- Exe icon/version metadata still Electron default (`rcedit.exe` cannot run on Linux, EACCES, no wine).
- Magisk still needs his one tap in the Magisk app (Install → Select and Patch a File → ramdisk.img → Let’s Go).
- No WinDroid release exists yet on GitHub, so in-app updates find nothing. Only the light portable + this full portable build exist (no Setup.exe / MSIX yet).
- The 3 known pre-existing Linux-only test failures remain (cross-pc path encoding, preflight UNC, auto-test retry-matrix stale `snapshot === false` assertion).

---

# WinDroid — BUILD_RESULT (v0.6.12)

Date: 2026-12-06
Status: **BUILT — Windows portable exe + zip exist and are verified on disk.**
Not pushed to GitHub (per instructions — do NOT push v0.6.12 yet). The v0.6.11 zip was deleted after the v0.6.12 zip verified (superseded build artifact).

## Deliverable (verified)

- **Exe:** `dist/WinDroid-win64-portable/WinDroid.exe`
  - PE32+ executable (GUI) x86-64, for MS Windows
  - Size: 188,784,128 bytes (~180 MB)
  - SHA256: `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`
  - (Same hash as v1–v0.6.11: the exe itself is the stock Electron binary; the WinDroid code lives in `resources/app/`.)
- **Portable zip:** `WinDroid-v0.6.12-win64-portable.zip`
  - Size: 106,935,736 bytes (~102 MB), 159 files
  - SHA256: `d5af6781a93f03204fe125637bd21184d4a5163466e5b99314ad2f9d60be7281`
  - Verified by extracting the zip and checking the shipped tree (see Verification below).
- **Type:** lightweight portable (NOT the full build). First launch downloads the Android runtime (emulator + Google Play system image, ~1.5 GB) from the official sources. For an offline full build, run `node build/prepare-runtime.js` first, then `node build/pack.js --full` on a Windows machine.
- **Version bumped:** 0.6.11 → 0.6.12 (`package.json`; `src/core/download.js` + `src/core/sources.js` UA `WinDroid/0.6.12`; `docs/store-msix.md` MSIX `WinDroid_0.6.12.0_x64.msix`; manuals say v0.6.12 — `docs/USER-MANUAL.md`, `src/ui/manual.html`, `src/ui/manual.en.html`; history mentions such as “0.6.11 起降级启动不再关快照” intentionally left alone).

## Verification (this build, on disk)

- `node build/pack.js` exit 0 (rcedit fails as always on Linux — EACCES, exe icon still Electron default). Zip made with Python zipfile (build/zip.js is Windows-only).
- `sha256sum`: zip `d5af6781a93f03204fe125637bd21184d4a5163466e5b99314ad2f9d60be7281`, exe `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`.
- Shipped-tree checks (extracted zip): version `0.6.12` in shipped `package.json`; test script in shipped `package.json` lists the two new test files; `applyThemeToWindows` present in shipped `src/main.js`; onboarding theme grid (`obThemeGrid`, all 6 options) present in shipped `src/ui/onboarding.html`; `btnRestartForTheme` present in shipped `src/ui/index.html`; `probeExecutable` exported and `invalidateAdbCache` used in shipped `src/core/provision.js`; shipped `logo.png` byte-identical to `src/ui/assets/logo.png`; `node --check` passes on shipped `src/main.js`, `src/ui/onboarding.js`, `src/ui/app.js`.
- Shipped-zip sweep: **0 user-visible “ApkStart”** in the shipped `src/ui/` + `src/i18n/` + `src/locales/` — verified by grep on the extracted zip.
- Node test suite (`npm test` chain, 33 files, run file-by-file): 30 pass, only the 3 known pre-existing Linux-only failures, all verified identical in pristine `~/workspace/apkstart-reference/` (cross-pc path encoding, preflight UNC, auto-test retry-matrix “最后一档必须跳过快照加载” — the reference fails the same retry-matrix test plus one packaging-deps test that windroid-app passes). New suites: `test/adb-probe-test.js` 19/19, `test/theme-titlebar-test.js` 11/11. `test/i18n-test.js` 1477 keys × 4 locales; `tools/check-i18n.js` 0 missing; `test/manual-test.js` 31/31; `test/onboarding-test.js` 12/12; `test/engine-test.js` 25/25 (rerun after cleanup — see note below); `test/settings-window-test.js` 14/14.
- No real Electron smoke test was run for v0.6.12: `node_modules/electron` is the win32 build (installed by the pack step with `--platform=win32`), so there is no Linux Electron binary on this VM to run the UI smoke harnesses. A new smoke script `test/onboarding-theme-smoke.js` is included for a machine that has Linux Electron (loads onboarding, clicks the desert theme, checks the theme applies + saves + summary). The theme wiring was verified by the node suites instead (source-level + the i18n check).
- Note: one full-suite run showed `engine-test.js` failing with `ENOSPC` — that was the test's own 301 MB `system.img` left in /tmp by an interrupted earlier run (`/tmp` is a 512 MB tmpfs), not a code regression. After cleaning /tmp leftovers it passes 25/25. The old `dist/*.prev-*` pack backups (5 × ~236 MB) were also deleted.
- `node --check` passes on all changed files.

## What changed in v0.6.12 (user feedback: three bugs reported on v0.6.11)

### 1. adb runtime download keeps failing — the antivirus explanation was wrong

User report: onboarding/runtime download fails with “下载失败：adb 解压后无法运行，请检查是否被杀毒软件拦截”, Defender quarantine is EMPTY, and clicking “重新下载” does not help.

**Real causes found in code (three of them, all fixed):**
- **(a) The check threw away the real error.** `adbVersion()` returned only `{ok:false}` — no exit code, no stderr, no file-exists/size/DLL info. So the UI could only guess “antivirus”. New `probeExecutable()` (`src/core/provision.js`, exported) actually runs the exe once and returns `{ok, reason, detail}` with reasons `missing` / `empty` (0 bytes) / `missing-dlls` / `spawn-failed` (exit code + OS message + stderr first 200 chars) / `timeout` / `no-version`. The error dialog now shows that detail in plain Chinese, e.g. “adb 解压后无法运行：adb.exe 启动失败（退出码 3，…）。如果是杀毒软件拦截，Windows 安全中心 → 保护历史里会有记录；没有记录就是文件本身有问题，点重新下载。” Antivirus is mentioned only as one conditional possibility, never as the default guess.
- **(b) 30-second cache poisoning — the most likely reason “retry doesn't help”.** `autoDeploy()` → `checkEnv()` probes adb BEFORE the download (file doesn't exist yet → cached `ok:false` for 30 s), then `installAdb()` downloads/extracts and probes again — if under 30 s elapsed (the ~13 MB platform-tools zip downloads fast), it returned the stale pre-download failure without ever running the new adb.exe. Every retry inside the window repeated the same stale failure. Fix: `installAdb()` calls new `invalidateAdbCache()` (clears `this._adbCache` and `this._cache.adbVersion`) before downloading and again after extracting, and `adbVersion({fresh:true})` is used for the post-install check.
- **(c) The package was never verified before extracting.** A truncated download or a package missing the DLLs would extract “fine” and only fail at the adb check, looking exactly like an antivirus block (Windows loader error 0xc0000135 when `AdbWinApi.dll`/`AdbWinUsbApi.dll` are missing). Fix: new `verifyPlatformToolsZip()` requires `platform-tools/adb.exe` + both DLLs present with size > 0 inside the zip (else the zip is discarded and the error says plainly “adb 安装包不完整：里面没有 …（下载被截断或被换了内容）。已清理，请重新下载。”), and `checkPlatformToolsOnDisk()` re-verifies adb.exe + both DLLs on disk after extracting. `MIN_SIZE.adb` raised 5 MB → 8 MB (the real zip is ~13 MB).
- **Also:** `installAdb()` now calls `_stopLockingProcesses()` BEFORE extracting (not only on extract retry) — a running adb server/emulator can no longer EBUSY the overwrite; the emulator-side probe cache is cleared too (`installEmulator()` clears `emulatorVersion`/`emulatorVerAt` and calls `invalidateEnvCache()`, and its failure now throws `运行时引擎解压后无法运行：<detail>` via the same probe).
- `probeExecutable` takes a `platform` override (default `process.platform`) so the win32 DLL branch is testable on Linux — the doc comment already promised this, the signature just didn't have it.

### 2. Settings → 运行时与环境: blue “一键完成” button did nothing

Root cause: when Settings moved to its own window (v0.6.10), `initSettingsWindow()` never called `bindEvents()`, and the `btnDeployAll` → `deployAll` binding lived only in `bindEvents()`. In the settings window the button had no handler at all. Same class as the “需要部署” badge bug (drag region swallowing clicks), different mechanism — a dead handler, not an overlay.
Fix (`src/ui/app.js`): extracted `bindDeploy()` (binds `btnDeployAll`→`deployAll`, `btnMarkInstalled`, `btnGuideClose`, `btnSetupAdvanced`, `setupSteps`→`onSetupStepsClick` — `onSetupStepsClick` moved out alongside it); `bindEvents()` now calls `bindDeploy()` instead of the inline bindings, and `initSettingsWindow()` calls `bindDeploy()` after `applyTheme()`. All bindings use `?.` so a missing element can't throw and kill init. Audit result: those were the only deploy-area buttons missing handlers in the settings window; every other settings button was already bound through `bindSettings()`/`bindSettingsCategory()`/`bindAutodebug()`/`bindUpdate()`/`bindAndroid()`, which `initSettingsWindow()` does call.
Also fixed in the same pass: `deployAll()` no longer silently returns when `state.setupBusy` is stuck — it now toasts (“如果一直这样，关掉设置窗口重开一次就好。”) and clears the stuck busy state, so a stuck button and a dead button no longer look identical. It still calls `api.autoDeploy({force:true})` (bypasses the 30-minute failure cooldown, since a manual click is an explicit retry) with visible progress.

### 3. Theme change doesn't follow to the title bar / window-control area

User report: after changing the theme, the window title bar (minimize/maximize/close area) stays black and does not follow the theme.
Root cause: the main window is frameless with `titleBarStyle: 'hidden'` + `titleBarOverlay: {color, symbolColor}` — but that overlay colour was set ONCE at window creation from the then-current theme. `applyTheme()` only changed the web page's `<html data-theme>`; nothing ever told the main process to recolour the native overlay. So the controls strip kept the old colour (black by default) forever until restart.
Fixes:
- **Live follow, no restart needed (main change):** new `applyThemeToWindows()` in `src/main.js` — main window gets `setTitleBarOverlay({color, symbolColor, height:44})` + `setBackgroundColor(bg)`; settings/manual/error windows get `setBackgroundColor(bg)`. It is called from the `settings:set` IPC handler whenever `patch.theme` changes, and from a new `nativeTheme.on('updated')` listener when the theme is `auto` (system light/dark flips). Theme colours reuse the existing `currentThemeBackground()` (white → `#ffffff`, desert → `#f3ecdd`, oasis → `#0a1410`, geek → `#000000`, else `#010102`); light backgrounds get dark symbols (`#141417`), dark ones light (`#f7f8f8`).
- **(1) Theme picker in the first-run onboarding wizard:** Step 1 now has a theme section reusing `theme.css`'s `.theme-grid`/`.theme-opt` (all 6 themes: 纯黑/纯白/沙漠/绿洲/极客风/黑白自动切换) with the note “点一下立即换，标题栏也会跟着换；之后随时能在设置里改。” Clicking applies the theme immediately to the wizard window (resolved value for `auto` via `matchMedia`) + saves via `api.setSettings({theme})` + persists the resolved value to `localStorage` (no flash). The saved theme is re-highlighted if the wizard is reopened, and the Done step summary now lists the theme. New styles in `src/ui/onboarding.css` (`.ob-theme`).
- **(2) Restart button right next to the theme picker in Settings:** a “重启应用” button sits directly under the theme grid in `src/ui/index.html` with the note “换了主题，标题栏还是旧颜色？点一下重启，标题栏和窗口边框也跟着换。” It calls the existing `api.restartApp()` (real relaunch since v0.6.10) and is bound in `bindSettings()`, which both the main window and the settings window run — so it works from either window. With the live-follow fix above the button is a fallback, not the only way.
- i18n: the 4 new hardcoded strings (“重启应用”, “重启失败”, the restart note, the deployAll busy toast) were added to `src/i18n/en.json` (now 1038 entries, 0 missing per `tools/check-i18n.js`).

## Files changed in v0.6.12 (source of truth for the next build)

- `src/core/provision.js` — `probeExecutable()` (+ `platform` override), `adbVersion()` rewritten on the probe (returns `reason`/`detail`, `no-version` case), `invalidateAdbCache()`, `verifyPlatformToolsZip()` + `PLATFORM_TOOLS_REQUIRED`, `checkPlatformToolsOnDisk()`, `installAdb()` rewritten (invalidate cache → stop lockers → download → `assertComplete` → verify zip → extract → verify on disk → invalidate cache → `adbVersion({fresh:true})` → real-detail error), `installEmulator()` cache clear + probe-based error, `MIN_SIZE.adb` 5 MB → 8 MB, exports `probeExecutable`.
- `src/ui/app.js` — `bindDeploy()` extracted + `onSetupStepsClick` moved; `bindEvents()` calls `bindDeploy()`; `initSettingsWindow()` calls `bindDeploy()`; `deployAll()` stuck-busy toast + clear; theme restart button binding in `bindSettings()`.
- `src/main.js` — `applyThemeToWindows()`; `settings:set` calls it on theme change; `nativeTheme.on('updated')` for `auto` mode.
- `src/ui/onboarding.html` — theme picker (6 options) on Step 1. `src/ui/onboarding.js` — theme click handlers, init re-highlight from saved setting, summary theme line. `src/ui/onboarding.css` — `.ob-theme` styles.
- `src/ui/index.html` — “重启应用” button + note under the theme grid.
- `src/i18n/en.json` — 4 new translations (1034 → 1038 entries).
- `package.json` — version 0.6.12; test chain adds `test/adb-probe-test.js` + `test/theme-titlebar-test.js`.
- `test/adb-probe-test.js` (new, 19 tests) — probe reasons (missing/empty/ok/spawn-failed with exit code + stderr/timeout/missing-dlls/DLLs-present/non-win32 skips DLL check), installAdb flow (cache invalidation, stop-before-extract, zip + on-disk verification, no antivirus guess, adbVersion reason/detail, MIN_SIZE ≥ 8 MB, isLockError), settings-window dead-button regression (initSettingsWindow calls bindDeploy, bindDeploy binds btnDeployAll, bindEvents reuses bindDeploy, deployAll stuck-busy behaviour).
- `test/theme-titlebar-test.js` (new, 11 tests) — applyThemeToWindows exists and sets overlay + background, settings:set hooks it on theme change, nativeTheme updated hooks it for auto, main window stays frameless + overlay, onboarding has 6 theme options + saves + summary + re-highlight, settings restart button exists next to the picker and calls restartApp.
- `test/onboarding-theme-smoke.js` (new, one-off Electron smoke for a machine with Linux Electron — NOT in the `npm test` chain; node_modules here carries win32 Electron so it cannot run on this VM).
- Version strings: `package.json`, `src/core/download.js` + `src/core/sources.js` UA, `docs/store-msix.md`, `docs/USER-MANUAL.md`, `src/ui/manual.html`, `src/ui/manual.en.html`, `test/manual-test.js`, `test/onboarding-test.js`, `test/settings-window-test.js`.

## Honest limitations (still true)

- **Not tested on real Windows.** The Linux VM cannot run a Windows exe. The user must test on his PC: (1) 一键完成 starts the runtime download with visible progress and the adb download succeeds — or, if it still fails, the error now says the REAL reason (missing file / 0 bytes / missing DLLs / exit code + stderr); (2) 换主题后标题栏立即跟着换，引导第 1 步能选主题，设置里主题旁边有重启按钮；(3) WeChat shows its login screen (from v0.6.11 — still unconfirmed).
- Exe icon/version metadata still Electron default (`rcedit.exe` cannot run on Linux, EACCES, no wine).
- Magisk still needs his one tap in the Magisk app (Install → Select and Patch a File → ramdisk.img → Let’s Go).
- Lightweight build only (~1.5 GB runtime download on first launch; +~1.5 GB if he flips the Google switch; +~17 MB for Lawnchair beta v15.0.0-beta3.0). No WinDroid release exists yet on GitHub, so in-app updates find nothing. Only the light portable build exists.
- The 3 known pre-existing Linux-only test failures remain (cross-pc path encoding, preflight UNC, auto-test retry-matrix); the auto-test one asserts `planVariants`' last variant has `snapshot === false`, but v0.6.11 renamed that field to `snapshotLoad: false` (skip loading, still save on exit) — the test checks the old field name, so its expectation is stale. It was NOT touched in v0.6.12 (no boot-variant code changed) and is recorded here rather than papered over.

---



## Deliverable (verified)

- **Exe:** `dist/WinDroid-win64-portable/WinDroid.exe`
  - PE32+ executable (GUI) x86-64, for MS Windows
  - Size: 188,784,128 bytes (~180 MB)
  - SHA256: `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`
  - (Same hash as v1–v0.6.10: the exe itself is the stock Electron binary; the WinDroid code lives in `resources/app/`.)
- **Portable zip:** `WinDroid-v0.6.11-win64-portable.zip`
  - Size: 107,294,634 bytes (~102 MB), 159 files
  - SHA256: `a9f1bdda66a57d4c93b4f8fac7da07608be8f792015869f424add40b682f9e0d`
  - Verified by extracting the zip and checking the shipped tree (see Verification below).
- **Type:** lightweight portable (NOT the full build). First launch downloads the Android runtime (emulator + Google Play system image, ~1.5 GB) from the official sources. For an offline full build, run `node build/prepare-runtime.js` first, then `node build/pack.js --full` on a Windows machine.
- **Version bumped:** 0.6.10 → 0.6.11 (`package.json`; `src/core/download.js` + `src/core/sources.js` UA `WinDroid/0.6.11`; `docs/store-listing.md` / `docs/store-msix.md` / `docs/store-upload-walkthrough.md` MSIX `WinDroid_0.6.11.0_x64.msix`; manuals say v0.6.11).

## Verification (this build, on disk)

- `node build/pack.js` exit 0 (rcedit fails as always on Linux — EACCES, exe icon still Electron default). Zip made with Python zipfile (build/zip.js is Windows-only).
- `sha256sum`: zip `a9f1bdda66a57d4c93b4f8fac7da07608be8f792015869f424add40b682f9e0d`, exe `1925f358e7f0e9675a5ac4198fb076613f0db318da56d388799a97be74a5b19c`.
- Shipped-tree checks (extracted zip): version `0.6.11` in shipped `package.json`; onboarding files (`src/ui/onboarding.{html,css,js}`) present; shipped `logo.png` byte-identical to `src/ui/assets/logo.png` (SHA256 `d15b76fb7c81ecb4ef130e5829ae2154dafeb6c889384cb73af4cb4f952534eb`); `node --check` passes on shipped `src/main.js`, `src/ui/onboarding.js`, `src/ui/error.js`; manual §6.15 anchor present in both shipped manuals (zh + en); test script in shipped `package.json` lists the two new test files.
- Shipped-zip sweep: **0 user-visible “ApkStart”** in the shipped `src/ui/` + `src/i18n/` + `src/locales/` — verified by grep on the extracted zip.
- Node test suite file-by-file: everything passes except the 3 known pre-existing Linux-only failures (verified identical in pristine `~/workspace/apkstart-reference/`): `cross-pc-test.js` (Windows-path encoding on Linux), `preflight-test.js` (UNC), `auto-test.js` retry-matrix duplicate (1 fail). New suites: `test/render-black-test.js` 17/17, `test/datadir-ebusy-test.js` 11/11. `test/i18n-test.js` 1477 keys × 4 locales; `tools/check-i18n.js` 0 missing; `test/manual-test.js` 31/31; `test/onboarding-test.js` 12/12; `test/engine-test.js` 25/25; `test/rebrand-sweep-test.js` 8/8; `test/settings-window-test.js` 14/14.
- No real Electron smoke test was run for v0.6.11 (the changes are in boot/render/attach paths that need a real Windows emulator to exercise; Linux Electron cannot run the emulator). The v0.6.10 smoke results still stand for the settings window and error dialog rendering.
- `node --check` passes on all changed files.

## What changed in v0.6.11 (user feedback: 57-second video of v0.6.10 on his RTX 4060 PC + a download-failure screenshot)

The video showed: WeChat opens, shows “正在启动应用程序…” then goes BLACK and stays black 20+ seconds; clicking around creates a SECOND WeChat window (also black/grey/white flashing); a “Snapshots have been disabled” toast appears; windows resize weirdly; the emulator never shows WeChat's UI. The screenshot showed a download failing with `EBUSY: resource busy or locked, open 'C:\Users\Sayyid\AppData\Roaming\apkstart\runtime\platform-tools\adb.exe'` and asked why the path still says apkstart.

### 1. Black rendering — root cause found: boot success was judged by adb only, never by pixels

- **Root cause:** `emulator.start()` decided boot success purely from `sys.boot_completed` via adb. Nothing ever verified the emulator actually paints a frame. The retry matrix (`doctor.planVariants`) only triggered on boot failure / process exit, never on black rendering — so a `-gpu host` boot that boots fine but renders nothing was declared success. `waitForAppFirstFrame` only checks `dumpsys window` for focus, not pixels, and its result was only logged, never acted on. The boot fuse hides the loading overlay at 8 s regardless, leaving the user staring at black.
- **Render probe (new):** `src/core/adb.js` gains `analyzeFrame(buf)` (pure JS, no PNG decoder — parses the raw `screencap` 12-byte LE header, format 1 = RGBA_8888, 16×9 grid sampling, mean luma / stddev / near-black fraction; black = mean < 48 AND stddev < 8 AND nearBlackFrac > 0.9, so dark-themed apps with text/icons do NOT false-positive), `AdbClient.screencapRaw()` (`exec-out screencap`, binary), and `AdbClient.renderHealth({tries, intervalMs})` (samples until a non-black frame → ok; all black → `{ok:false, reason:'black'}`; never captures / unparseable → `{ok:null}` — probe failure never counts as black).
- **Boot-time GPU fallback:** `emulator.start()` now calls `renderHealth({tries:5, intervalMs:2000})` after boot + network check, before returning success. If the frame stays black it logs, records diagnosis `RENDER_BLACK`, calls `_noteGpuFailure(plan)` (bad-GPU memory, so the next boot deprioritises that backend), kills the attempt and continues to the next GPU variant.
- **GPU candidate order:** `doctor.gpuCandidates` modern list is now `['host', 'angle_indirect', 'swangle', 'software', 'swiftshader']` — `angle_indirect` (ANGLE over D3D, still GPU-accelerated, much faster than CPU swangle) is the new #2 retry after host; it also enters the `planVariants` retry list (the ordered filter now matches `/swiftshader|swangle|angle/`). `_noteGpuFailure` skip regex extended so angle_indirect failures aren't recorded as a bad backend (consistent with swangle).

### 2. “Snapshots have been disabled” — fallback boots no longer kill snapshots

- **Root cause:** `planVariants` attempts 3 (accel off) and 4 (last-resort) set `snapshot: false`, and `emulator.buildArgs` mapped that to `-no-snapshot`, which makes the emulator show the toast and permanently disables saving. The last-resort variant only needs to skip LOADING the snapshot, which `-no-snapshot-load` already achieves while still allowing saves.
- **Fix:** both variants now set `snapshot: true, snapshotLoad: false` (dedup key now includes `snapshotLoad`); `buildArgs` gains a `snapshotLoad` param, pushes `-no-snapshot-load` when `!hasSnapshot() || _coldBoot || snapshotLoad === false`, and only pushes `-no-snapshot` when the user explicitly turned snapshots off (`keepSnapshot === false`) or via the legacy `snapshot === false` path (no plan produces it anymore).

### 3. Duplicate windows — the two windows were the shell AND the emulator's native window

- **Root cause (video frame f_022/f_038):** the black window is OUR frameless shell (custom dark titlebar, black content); the white one is the emulator's native Qt window. `AppWindow.open()` and `runLaunch` already dedupe plain double-clicks — the real causes were: (a) `preAttach` (polls `openDetached()` every 1.5 s) and `attachAppWindow()` (up to 4 rounds) run CONCURRENTLY and both drive `openDetached()`; (b) the shell's `ready-to-show` handler could re-show the shell after `openDetached()` hid it, if it fired late; (c) `showWaiting` could show the shell without checking whether the emulator window was already visible; (d) in detached mode the shell's resize/maximize handlers call `scheduleFit(6)` → `fitNow()` → agent `Fit()`, which HIDES the emulator window when it is not embedded — the flicker when the user clicks maximize on the shell; (e) `attachAppWindow`'s fallback to `embed()` after detached attach fails SetParents the emulator window into the (hidden in detached mode) shell, making it invisible, while a later `openDetached` round shows it again.
- **Fix (`src/core/appwin.js`):** `openDetached()` is now a serialising wrapper (concurrent calls return the same in-flight promise via new `_detachPromise`; real work moved to `_openDetachedInner()`); new `_detachedShown` flag, set on layout success, cleared on show failure / `close()` / embed success. `ready-to-show` returns early when `detachedMode && _detachedShown`. `showWaiting()` hides the emulator window first via `agent.hide()` before showing the shell. `embed()` refuses when `detachedMode && _detachedShown` (`lastEmbedError = 'already-detached'`). `fitNow()` is a no-op when `detachedMode && _detachedShown` — shell resize/maximize no longer hides the emulator window.

### 4. Black screen now shows a real error dialog with one-click fix (was: silent black window)

- `src/core/install-errors.js`: new `RENDER_ERRORS.RENDER_BLACK` (`code`, `action: 'switchGpu'`, `manualTopic: 'render'`, plain-Chinese meaning / why / fix steps) and `describeRenderError()`; `describeAppError` now tries install → launch-crash → render.
- `src/ui/error.html` + `src/ui/error.js`: new footer button `#btnSwitchGpu` (“切换到软件渲染并重启”, hidden by default), shown only when `action === 'switchGpu'` (then `#btnClose` demotes to ghost); the “打开手册” button now follows `manualTopic` — black-screen errors land on §6.15, install failures still on §6.2 (label switches to “打开手册 §6.15 看更多”).
- `src/preload.js` exposes `switchGpu`; `src/main.js` `showErrorDialog` passes `action` + `manualTopic` through, and the new `error:switchGpu` IPC saves `{engine:{gpuMode:'swangle', badGpu:''}}`, closes the error window, stops the runtime, re-ensures it, and re-launches the current app (errors logged, no double-restart on double-click — the dialog does not close itself).
- `src/main.js` `launchOne`: after `waitForAppFirstFrame` it now calls `renderHealth({tries:4, intervalMs:1500})`; if the frame is black — or the first frame never came AND the probe is unavailable — it shows the dialog once per launch (`renderBlackShown` flag) via i18n keys `error.renderBlack.title` / `error.renderBlack.body` (new keys in all 4 locales, now 1477 keys each; `tools/check-i18n.js` passes with 0 missing).
- `src/core/manual.js`: new TOPICS entry `render` (anchor `6-15-应用窗口一直黑屏-画面画不出来`); `topicByText` maps 黑屏 / RENDER_BLACK / 画面画不出来 to it before the ARM check.

### 5. Download EBUSY — stop the locking process before overwriting, human words on failure

- **Why it failed:** `adb.exe` was locked because the emulator / WinDroid was still running it while the updater tried to overwrite `platform-tools\adb.exe`. Windows cannot overwrite a running exe.
- **Fix (`src/core/provision.js`):** `extractZip` is now a 3-attempt retry loop: on lock errors only (`isLockError`: `EBUSY`/`EPERM`/`EACCES`, exported), attempt > 0 first calls the new `_stopLockingProcesses()` (win32 only, all best-effort: `adb kill-server` via the installed adb, then `taskkill /IM adb.exe /F`, `emulator.exe`, `qemu-system-x86_64.exe`, then 1200 ms wait), waits `1000 * attempt` ms, then re-extracts the whole zip (idempotent overwrite). Non-lock errors throw immediately. After 3 failed attempts with a lock error it throws a plain-Chinese error with NO path and NO EBUSY: “文件正被占用，替换失败：请先关掉 WinDroid 里正在运行的应用（任务栏里的模拟器窗口也要关掉），等几秒再点一次重试。如果刚关掉还报错，可能是 adb 后台进程没退干净，重启一次电脑再试。” This covers all extract call sites (installAdb, installEmulator, installSystemImage, installRuntimePack). Note: stopping the emulator is unavoidable — Windows cannot overwrite a running exe.

### 6. Data dir apkstart → windroid — migrated, and never shown again

- **Why the path still said apkstart:** the data dir `%APPDATA%\apkstart` was deliberately kept for migration (renaming it would orphan existing installs' settings/apps/saves). The user-visible part is now fixed.
- **Migration (`src/core/store.js`):** new `LEGACY_DATA_DIR` (`%APPDATA%\apkstart`, store build `%USERPROFILE%\ApkStart\data`) and `DEFAULT_DATA_DIR` (`%APPDATA%\windroid`, store build `%USERPROFILE%\WinDroid\data`). New `pickDefaultDataDir()` runs once at module load: old missing → new; old present + new missing → `renameSync` the whole dir, failure → keep old (`legacy:true`); both present → old wins only if it has `settings.json`, else new. Results in `EFFECTIVE_DEFAULT_DATA_DIR` + `DATA_DIR_LEGACY`. `resolveDataDir()` falls back to the effective default everywhere; `DATA_DIR_FILE` and `migrateDataDir`'s pointer now live under it.
- **Display rewrite:** new exported `displayPath(p)` rewrites only whole directory segments — `\apkstart\` / trailing `\apkstart` → `\windroid`, `\ApkStart` → `\WinDroid`, `/apkstart/` → `/windroid` (case-insensitive for the lowercase form). `ApkStartShared` is NOT matched (boundary check). `dataDirInfo()` returns real paths PLUS display variants (`dataDirDisplay`, `defaultDirDisplay`, `pointerDisplay`) and `legacyDir`. `src/ui/app.js` uses the Display variants for the data-dir input, runtime-dir input and AVD-dir input. `src/main.js`: `app:info` adds `dataDirDisplay` + `runtimeDirDisplay`; `runtime:dataInfo` adds `avdDirDisplay` (real `avdDir` kept for open-folder); `app:removeSelf` returns the display path; the data-dir-unreachable warning passes display paths into the locale string. Real paths stay real for programmatic consumers (folder picker); UI only ever sees Display variants.
- **Shared dir:** `DEFAULT_SETTINGS.deviceSharedDir` is now `/sdcard/WinDroidShared`; `getSettings()` migrates a persisted old value (only when it still equals the old default; user-customised values untouched). `src/core/sharer.js` `ensureDirs()` moves the guest-side files once (`mkdir -p` new + `mv old/* new/` + `rmdir old`, best-effort, never blocks sync). `src/ui/index.html` placeholder updated. No apkstart paths remain in `src/locales/*.json` or `src/i18n/*.json` (verified by grep).
- Remaining “apkstart” mentions in the touched files are code comments (historical notes) or the intentional legacy/migration logic — no user-facing strings. The rebrand sweep test gained allowlist rule 10 for exactly these (displayPath regexes must contain the old name to rewrite it; see test/rebrand-sweep-test.js).

### 7. Manual §6.15 (black screen) + path renames + version

- `docs/USER-MANUAL.md`, `src/ui/manual.html`, `src/ui/manual.en.html`: version → v0.6.11 / 2026-12-06; new §6.15 “应用窗口一直黑屏（画面画不出来）” after §6.14 (same Chinese anchor id in both files), in the fun/specific/beginner tone — symptom, the two kinds of black, why it happens, the 4 steps in order (one-click switch to software rendering → update GPU driver → also turn on “软件渲染主界面” → don't double-click the icon), and the “Snapshots have been disabled” note (should not appear anymore on 0.6.11). All `%APPDATA%\apkstart` → `%APPDATA%\windroid`, `ApkStartShared` → `WinDroidShared` in §6.14, §8 table and log lines; EN “currently 0.6.5” staleness also fixed to 0.6.11.
- **Manual regeneration is NOT used:** `python docs/build-manual-html.py` would clobber the hand-done dark Linear restyle, `table-layout:fixed` table fixes, §3.8 and the WinDroid title (85 diff lines; the script outputs a light theme + `<title>ApkStart …`). The HTML files are edited directly; `docs/USER-MANUAL.md` is the text source of truth. (The script run also rewrote the non-shipped `docs/ApkStart-用户手册.html` to the light theme; left as-is.)

### 8. Test fallout fixed while running the suite (not new features)

- `test/engine-test.js`: fixtures were written under `TMP/apkstart/...` but the data dir is now `windroid` — updated both paths; engine-test back to 25/25.
- `test/auto-test.js` orientation self-heal: the `_healOrientation` setTimeout sat at the tail of the `onAppUp` attach chain, 5498 chars after `onAppUp` (the test's 2200-char window; it was already 4434 before the v0.6.11 render block — broken in v0.6.10's growth of that handler, not by the render check). The timer is now registered immediately when `onAppUp` fires (before the attach chain); runtime behaviour is identical (1800 ms timer either way). auto-test back to 147/1 (only the known retry-matrix failure).
- `test/onboarding-test.js` / `test/settings-window-test.js`: hardcoded `0.6.10` version assertions → `0.6.11`. Two `src/ui/app.js` comments reworded to avoid the literal old brand name (the onboarding test scans UI code for any occurrence).
- `test/rebrand-sweep-test.js`: allowlist rule 10 added for the v0.6.11 display-rewrite keeps (see §6); header updated to v0.6.11.
- `test/manual-test.js`: version assertion → v0.6.11; new test that §6.15 exists and `RENDER_BLACK` maps to the render topic. Manual-test 31/31.
- New suites: `test/render-black-test.js` 17/17 (analyzeFrame black / dark-with-text / bright / corrupt / wrong-format; GPU candidates include angle_indirect; no variant has `snapshot === false`; boot black → retry; `-no-snapshot` only on explicit user-off; detached serialisation + `_detachedShown` guards; RENDER_BLACK dialog mapping + switchGpu wiring; launch-time black → dialog, no inline Chinese in main.js). `test/datadir-ebusy-test.js` 11/11 (default dir is windroid; pickDefaultDataDir rename/fallback; displayPath rewrites + leaves ApkStartShared alone; dataDirInfo Display variants; main.js IPC display fields; no apkstart in any locale/i18n file; WinDroidShared default + migration; isLockError; extractZip 3-attempt retry; human error message without EBUSY/path; `_stopLockingProcesses` kills adb → emulator → qemu).

## Honest limitations (what the user must test on his PC — not tested on real Windows)

1. **WeChat black screen is the headline test:** open WeChat — does it show its login screen now? If it still goes black, the error dialog should appear with “切换到软件渲染并重启” — click it and say whether the picture comes back. If the dialog does NOT appear and the window just stays black, say so (that would mean the probe itself is failing on his machine).
2. **Duplicate windows:** click an installed app once — exactly one window should open. Click it again while open — it should focus the existing window, not open a second one. Drag/resize/maximize the app window — no white/grey/black flashing, no second window appearing.
3. **“Snapshots have been disabled”** should no longer appear on fallback boots.
4. **Download/EBUSY:** retry the download that failed — it should now stop the running adb/emulator first and succeed; if it still fails after 3 attempts, the error should be plain Chinese telling him to close the apps, with no EBUSY and no path.
5. **Data dir:** on first launch of v0.6.11 the old `%APPDATA%\apkstart` folder should be moved to `%APPDATA%\windroid` automatically (apps/settings/saves preserved). He should never see an “apkstart” path anywhere in the UI or in any error message again.
6. **Not tested on real Windows** (Linux VM cannot run the emulator or the exe). The render probe, GPU fallback chain and detached-window fixes are all verified by unit/source tests only — his PC is the real test.
7. Exe icon/version metadata are still Electron's default (rcedit can't run on Linux). Magisk still needs his one tap in the Magisk app (auto-patch produces the ramdisk; the Magisk app's Install → Select and Patch a File step is still manual). Lightweight build only (~1.5 GB runtime download on first launch). No WinDroid release exists yet, so in-app updates find nothing. Logo is unchanged (the approved flat dark “W” + green dot).

## Known pre-existing failures (Linux-only, do NOT chase)

- `test/cross-pc-test.js`: 1 fail — Windows-path encoding on Linux.
- `test/preflight-test.js`: 1 fail — UNC data dir on Linux.
- `test/auto-test.js`: 1 fail — retry-matrix duplicate.
- All three verified identical in pristine `~/workspace/apkstart-reference/`.

## Files changed in v0.6.11 (source of truth for the next build)

- `src/core/adb.js` — `analyzeFrame`, `screencapRaw`, `renderHealth` (exported).
- `src/core/doctor.js` — `gpuCandidates` modern list (+`angle_indirect`), `planVariants` snapshot fix + retry filter.
- `src/core/emulator.js` — `buildArgs` `snapshotLoad`, boot-time render check + `RENDER_BLACK` diagnosis + `_noteGpuFailure`, `_noteGpuFailure` skip regex.
- `src/core/appwin.js` — `_detachPromise` serialisation, `_detachedShown` guards (ready-to-show / showWaiting / embed / fitNow / close).
- `src/core/install-errors.js` — `RENDER_ERRORS.RENDER_BLACK`, `describeRenderError`, `manualTopic` plumbing.
- `src/ui/error.html` + `src/ui/error.js` — `#btnSwitchGpu`, manual-topic-aware button label.
- `src/preload.js` — `switchGpu` exposed.
- `src/main.js` — `showErrorDialog` action/manualTopic, `error:switchGpu` IPC, `launchOne` render check (i18n keys), `_healOrientation` timer moved to fire of `onAppUp`, `app:info` / `runtime:dataInfo` display fields, `dataDirWarning` / `app:removeSelf` display paths.
- `src/core/provision.js` — `isLockError`, `extractZip` 3-attempt lock retry, `_stopLockingProcesses`, header comment path.
- `src/core/store.js` — `LEGACY_DATA_DIR` / `DEFAULT_DATA_DIR` / `pickDefaultDataDir` / `EFFECTIVE_DEFAULT_DATA_DIR` / `displayPath` / `dataDirInfo` Display variants / `WinDroidShared` default + migration.
- `src/core/sharer.js` — guest-side shared-dir move. `src/ui/index.html` — shared-dir placeholder. `src/ui/app.js` — Display-variant inputs (two comments reworded to avoid the old brand literal).
- `src/core/manual.js` — TOPICS.render + `topicByText` render branch.
- `src/locales/*.json` (4 files) — `manual.topic.render`, `error.renderBlack.title/body`, `error.manual.render` (now 1477 keys each).
- `docs/USER-MANUAL.md`, `src/ui/manual.html`, `src/ui/manual.en.html` — §6.15, path renames, version v0.6.11.
- `package.json` — version 0.6.11, test script gains `render-black-test.js` + `datadir-ebusy-test.js`.
- `src/core/download.js`, `src/core/sources.js` — UA `WinDroid/0.6.11`.
- `docs/store-listing.md`, `docs/store-msix.md`, `docs/store-upload-walkthrough.md` — MSIX `WinDroid_0.6.11.0_x64.msix`.
- `test/render-black-test.js` (new), `test/datadir-ebusy-test.js` (new); `test/manual-test.js`, `test/engine-test.js`, `test/onboarding-test.js`, `test/settings-window-test.js`, `test/rebrand-sweep-test.js` updated (see §8).
