# WinDroid — BUILD_RESULT (v0.6.11)

Date: 2026-12-06
Status: **BUILT — Windows portable exe + zip exist and are verified on disk.**
Not pushed to GitHub (per instructions). The v0.6.10 zip was deleted after the v0.6.11 zip verified (superseded build artifact).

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
