'use strict';
/**
 * 运行时自举（Provisioning）
 *
 * WinDroid 不依赖任何第三方模拟器：adb、QEMU、系统镜像全部由自己下载/校验/管理。
 * 所有运行时文件都放在 %APPDATA%\windroid\runtime 下，保证在任何安装位置都可写。
 * （v0.6.11 前是 %APPDATA%\apkstart，启动时一次性搬过来，见 store.js。）
 */
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { spawn, execFile } = require('child_process');
const { t } = require('./i18n');
const store = require('./store');
const doctor = require('./doctor');
const { download, downloadAny, downloadAnyParallel, downloadMulti, head, discardPartial } = require('./download');
const { ZipArchive, ZipFile, resolveZipEntry } = require('./zip');
const { Sources } = require('./sources');
const { cmpVer } = require('./version');

const IS_WIN = process.platform === 'win32';

const SOURCES = {
  adb: [
    'https://dl.google.com/android/repository/platform-tools-latest-windows.zip',
  ],
  qemuIndex: 'https://qemu.weilnetz.de/w64/',
  qemuFallback: [
    'https://qemu.weilnetz.de/w64/qemu-w64-setup-20260811.exe',
  ],
  // Google 官方 SDK 索引：emulator 与系统镜像的真实地址从这里动态解析，不写死版本号
  sdkIndex: 'https://dl.google.com/android/repository/repository2-3.xml',
  sysImgIndexes: [
    'https://dl.google.com/android/repository/sys-img/android/sys-img2-3.xml',
    'https://dl.google.com/android/repository/sys-img/google_apis/sys-img2-3.xml',
  ],
  aehdFallback: 'https://dl.google.com/android/repository/aehd-windows_v2.2.zip',
  // 兜底：索引不可用时直接用的已知版本
  emulatorFallback: 'https://dl.google.com/android/repository/emulator-windows_x64-16847572.zip',
  sysimgFallback: 'https://dl.google.com/android/repository/sys-img/google_apis_playstore/x86_64-34_r14.zip',
  // ARM 兼容镜像（Google Play 版，内置 native bridge）
  playImgIndex: 'https://dl.google.com/android/repository/sys-img/google_apis_playstore/sys-img2-3.xml',
  playImgFallback: 'https://dl.google.com/android/repository/sys-img/google_apis_playstore/x86_64-34_r14.zip',
  // Android-x86 9.0-r2（x86_64）：仅在用户已自备 ISO 时使用
  iso: [
    'https://master.dl.sourceforge.net/project/android-x86/Release%209.0/android-x86_64-9.0-r2.iso?viasf=1',
    'https://nchc.dl.sourceforge.net/project/android-x86/Release%209.0/android-x86_64-9.0-r2.iso',
    'https://phoenixnap.dl.sourceforge.net/project/android-x86/Release%209.0/android-x86_64-9.0-r2.iso',
    'https://downloads.sourceforge.net/project/android-x86/Release%209.0/android-x86_64-9.0-r2.iso',
  ],
  isoSizeHint: 900 * 1024 * 1024,
  // 轻量版（不带运行时）从这里拿「运行时整包」：本项目自己的 GitHub Release。
  // 以前轻量版要从 dl.google.com 分别下 emulator / 系统镜像，国内网络经常
  // 卡在几十 KB/s 甚至直接 404；改成整包 + 本项目 GitHub 之后，下载源和更新源
  // 是同一个地方，出了问题也只需要在一个地方修。
  ghReleaseApi: 'https://api.github.com/repos/dee211-debug/WinDroid/releases',
  ghReleasePage: 'https://github.com/dee211-debug/WinDroid/releases',
  // 同内容的 Gitee 镜像：国内直连 api.github.com 常常几十秒才响应，Gitee 一般几百毫秒。
  // 两边都问一次，谁先给出「带运行时整包的最高版本」就用谁。
  giteeReleaseApi: 'https://api.github.com/repos/dee211-debug/WinDroid/releases',
  giteeReleasePage: 'https://github.com/dee211-debug/WinDroid/releases',
};

/**
 * SDK 索引里的 <url> 是相对路径，基准目录各不相同：
 *   repository2-3.xml      → https://dl.google.com/android/repository/
 *   sys-img/android/*.xml  → https://dl.google.com/android/repository/sys-img/android/
 * 所以基准目录一律取「索引文件自身所在目录」。此前直接拿文件名当 URL 会抛 Invalid URL。
 */
const REPO_BASE = 'https://dl.google.com/android/repository/';

function baseOf(indexUrl) {
  const s = String(indexUrl || '');
  const i = s.lastIndexOf('/');
  return i > 0 ? s.slice(0, i + 1) : REPO_BASE;
}

function absUrl(u, base = REPO_BASE) {
  const s = String(u || '').trim();
  if (!s) return '';
  if (/^[a-z][a-z0-9+.-]*:\/\//i.test(s)) return s;
  return base + s.replace(/^\/+/, '');
}

/**
 * 只保留一份「通用基础镜像」。
 * 旧版默认 AOSP API30 + 可选 API34 Play 兼容镜像，导致：
 *   - 用户装国产 ARM 应用时必然失败，还要手动切镜像（实用门槛）；
 *   - 两份镜像各 0.6~3GB，运行时目录动辄十几 GB；
 *   - 切换镜像要 wipe-data，已装应用全丢。
 * 现在统一为 Android 14 Google Play x86_64：x86 应用、ARM 应用、GMS 都能跑，
 * 全机只存一份只读基础层（容器式共享），按需下载一次即可。
 */
const PLAY_SYSIMG = { api: '34', tag: 'google_apis_playstore', abi: 'x86_64' };
// WinDroid: Google 环境关掉时用的纯净镜像（同 API 34，没有 GMS/Play 商店）。
// 地址不写死，从 google_apis 索引动态解析（见 resolveAospUrl）。
const AOSP_SYSIMG = { api: '34', tag: 'google_apis', abi: 'x86_64' };
// WinDroid: Play Store 镜像是默认镜像。defaultSystemImage() 来自
// src/core/play-image.js（Google Play x86_64, API 34）；这里用它校验
// PLAY_SYSIMG 的 api 与之一致，改 play-image.js 里的默认就会在这里生效。
const _windroidPlayDefault = require('./play-image').defaultSystemImage();
if (String(_windroidPlayDefault.api) !== PLAY_SYSIMG.api) {
  throw new Error(`WinDroid: play-image default api (${_windroidPlayDefault.api}) != PLAY_SYSIMG api (${PLAY_SYSIMG.api})`);
}
const DEFAULT_SYSIMG = PLAY_SYSIMG;

const MIN_SIZE = {
  // v0.6.13: 曾是 8MB，但 Google 现在的 platform-tools zip 只有 7.8MB
  // （2026-11-16 版实测 8,188,601 字节，zip 本身完整、adb.exe + 两个 DLL 都在）。
  // 硬编码 8MB 会把每个完整包都判成「下载不完整」—— 这就是用户和 CI 上
  // 「adb 安装包下载不完整（7.8 MB）」的真正原因，不是网络、不是杀毒软件。
  // 真正的完整性由 verifyPlatformToolsZip + 落盘校验 + adbVersion 探查来保证，
  // 这里只拦明显截断的包（<5MB）。
  adb: 5 * 1024 * 1024,
  qemu: 60 * 1024 * 1024,
  iso: 400 * 1024 * 1024,
  disk: 1024 * 1024,
  emulator: 200 * 1024 * 1024,
  sysimg: 300 * 1024 * 1024,
  aeHD: 64 * 1024,
};

function run(cmd, args, { timeout = 60000, cwd, windowsHide = true } = {}) {
  return new Promise((resolve) => {
    execFile(cmd, args, { timeout, cwd, windowsHide, maxBuffer: 8 * 1024 * 1024 }, (err, stdout, stderr) => {
      resolve({ ok: !err, code: err ? (err.code ?? 1) : 0, stdout: String(stdout || ''), stderr: String(stderr || ''), error: err });
    });
  });
}

function fileSize(p) {
  try { return fs.statSync(p).size; } catch (_) { return 0; }
}

/**
 * 真正跑一次可执行文件并说清「为什么不行」，而不是只返回 ok:false。
 *
 * 背景（v0.6.12）：用户机器上 adb 反复报「解压后无法运行，请检查是否被杀毒软件
 * 拦截」，但 Windows Defender 隔离区里什么都没有、点重试也没用。旧的 adbVersion()
 * 把 spawn 的真实错误（退出码、stderr、文件缺失、缺 DLL）全丢了，只剩一句猜
 * 测是杀毒软件——谁都没法定位。现在 probe 返回 {ok, reason, detail}：
 *   missing      文件根本不存在
 *   empty        文件是 0 字节（解压/下载没写完）
 *   missing-dlls adb.exe 在，但同目录缺 AdbWinApi.dll / AdbWinUsbApi.dll
 *                （安装包不完整——最常见的真因；杀毒软件通常是背锅的）
 *   spawn-failed 启动失败：退出码 / 系统报错原文 / stderr 前 200 字
 *   timeout      10 秒没跑完（机器极慢或进程挂住）
 *   no-version   跑起来了但输出里没有版本号（文件不对、不是 adb）
 * `platform` 只为测试注入，默认 process.platform；DLL 检查只在 win32 做。
 */
async function probeExecutable(exe, args, { timeout = 10000, dlls = [], platform = process.platform } = {}) {
  let size = 0;
  try { size = fs.statSync(exe).size; } catch (_) {
    return { ok: false, reason: 'missing', detail: `找不到文件：${exe}` };
  }
  if (size <= 0) {
    return { ok: false, reason: 'empty', detail: `文件是 0 字节（没写完）：${exe}` };
  }
  if (platform === 'win32' && dlls.length) {
    const missingDlls = dlls.filter((d) => !fs.existsSync(path.join(path.dirname(exe), d)));
    if (missingDlls.length) {
      return {
        ok: false, reason: 'missing-dlls',
        detail: `adb.exe 已解压（${(size / 1048576).toFixed(1)} MB），但同目录缺少 ${missingDlls.join('、')} —— 安装包不完整，重新下载一般就能好`,
      };
    }
  }
  const r = await run(exe, args, { timeout });
  if (!r.ok) {
    const err = r.error;
    const code = err && err.code !== undefined ? String(err.code) : String(r.code);
    const sysMsg = err && err.message ? err.message : '';
    const std = String(r.stderr || '').trim().slice(0, 200);
    const killed = err && (err.signal === 'SIGTERM' || code === 'ETIMEDOUT');
    return {
      ok: false,
      reason: killed ? 'timeout' : 'spawn-failed',
      detail: killed
        ? `adb.exe 10 秒没跑完（可能被挂住了），请重启一次电脑再试`
        : `adb.exe 启动失败（退出码 ${code}${sysMsg ? `，${sysMsg}` : ''}${std ? `，${std}` : ''}）。如果是杀毒软件拦截，Windows 安全中心 → 保护历史里会有记录；没有记录就是文件本身有问题，点重新下载`,
    };
  }
  return { ok: true, stdout: r.stdout, stderr: r.stderr };
}


/**
 * 是不是「文件被占着写不进去」的错误：EBUSY（文件正被使用）、EPERM/EACCES
 *（Windows 上 OneDrive 同步、杀软扫描、另一个进程独占时也常报这两个）。
 * 只有这类错误值得停进程再重试；磁盘满、包损坏重试也没用。
 */
function isLockError(e) {
  const c = String((e && e.code) || '');
  return c === 'EBUSY' || c === 'EPERM' || c === 'EACCES';
}

/**
 * 目录可写性探测（结果按目录缓存）。
 *
 * 为什么不用 fs.accessSync(dir, W_OK)：Windows 上它只看「只读」文件属性、
 * 不看 ACL，对 C:\Program Files\WindowsApps\...（MSIX 安装目录）会给出错误的
 * 「可写」结论，然后 .img.xz 展开到一半才失败。这里真的写一个探测文件再删掉。
 */
const _dirWritableCache = new Map();
function provisionDirWritable(dir) {
  if (_dirWritableCache.has(dir)) return _dirWritableCache.get(dir);
  let ok = false;
  try {
    fs.mkdirSync(dir, { recursive: true });
    const probe = path.join(dir, `.windroid-wtest-${process.pid}-${Date.now()}`);
    fs.writeFileSync(probe, 'x');
    fs.rmSync(probe, { force: true });
    ok = true;
  } catch (_) {
    ok = false;
  }
  _dirWritableCache.set(dir, ok);
  return ok;
}

/**
 * 解压前验 platform-tools 安装包：必须含 adb.exe + 两个 DLL，缺一个都算包不完整。
 * Google 官方包一直是这个结构；缺 DLL 的包解完 adb 也跑不起来（Windows 报
 * 0xc0000135），以前要等最后一步才露馅。包坏了就直接说包坏了，别赖杀毒软件。
 */
const PLATFORM_TOOLS_REQUIRED = [
  'platform-tools/adb.exe',
  'platform-tools/AdbWinApi.dll',
  'platform-tools/AdbWinUsbApi.dll',
];
function verifyPlatformToolsZip(zipPath) {
  const zip = new ZipArchive(fs.readFileSync(zipPath));
  const missing = PLATFORM_TOOLS_REQUIRED.filter((n) => {
    const e = zip.entries.get(n);
    return !e || e.uncompSize <= 0;
  });
  if (missing.length) {
    discardPartial(zipPath);
    throw new Error(`adb 安装包不完整：里面没有 ${missing.map((n) => n.split('/')[1]).join('、')}（下载被截断或被换了内容）。已清理，请点重新下载。`);
  }
}

/** 落盘校验：adb.exe + 两个 DLL 必须在磁盘上且大小正常。 */
function checkPlatformToolsOnDisk(adbDir) {
  const missing = [];
  for (const f of ['adb.exe', 'AdbWinApi.dll', 'AdbWinUsbApi.dll']) {
    const fp = path.join(adbDir, f);
    let size = 0;
    try { size = fs.statSync(fp).size; } catch (_) { /* 不存在 */ }
    if (size <= 0) missing.push(f);
  }
  if (missing.length) return { ok: false, detail: `缺少 ${missing.join('、')}` };
  return { ok: true };
}

/**
 * 下载完的完整性检查。不通过就**删掉这个不完整文件**。
 *
 * 以前这里只抛错、不删文件，于是 tmp 里永远留着一个半截 zip。下次进来
 * download() 看到已有文件就带 Range 续传 —— 若服务器/源变了，续传来的字节
 * 和前半截拼不上，又失败、又留半截…… 用户看到的就是「一直重复下载」。
 */
function assertComplete(file, minBytes, label) {
  const size = fileSize(file);
  if (size >= minBytes) return size;
  discardPartial(file);
  throw new Error(`${label}下载不完整（${(size / 1048576).toFixed(1)} MB），已清理，请重试`);
}

/**
 * 环境探测结果的落盘缓存。
 *
 * `emulator -version` 与 `emulator -accel-check` 每次都要新起一个 emulator 进程，
 * 在 Windows 上实测 1~3 秒；而这两项在「引擎/驱动没变」时结果恒定。
 * 以前只在内存里缓存 30 秒，等于每次冷启动都要重付一遍，而且这几秒正好卡在
 * 用户点开应用的那一刻。这里按「exe 大小+修改时间 + AEHD 驱动时间 + WHPX 组件」
 * 做指纹落到 %APPDATA%，软硬件一换自动失效。
 */
const ENV_CACHE_TTL = 6 * 60 * 60 * 1000;
const ENV_CACHE_NEG_TTL = 10 * 60 * 1000; // 加速「不可用」只信 10 分钟：用户可能刚去开了虚拟化

function envCacheFile() {
  return path.join(store.DATA_DIR, 'cache', 'env.json');
}

function statKey(p) {
  try {
    const s = fs.statSync(p);
    return `${s.size}:${Math.round(s.mtimeMs)}`;
  } catch (_) { return ''; }
}

class Provisioner {
  constructor(appRoot, opts = {}) {
    // v0.6.13 verifyOnly：只在 Linux 上组装 Windows 完整版时用
    // （build/fetch-runtime.js 在非 win32 上自动开）。
    // Windows 的 adb.exe / emulator.exe 在 Linux 上根本跑不起来，
    // 安装后的「跑一次验版本」必然失败——不是文件坏了，是平台不对。
    // verifyOnly 下只验「文件在、大小正常」，不执行 exe；线上 Windows
    // 流程不受影响（默认关闭）。
    this._verifyOnly = !!opts.verifyOnly;
    this.appRoot = appRoot;
    this._hypervisor = null;
    this._cache = { adbVersion: '', qemuVersion: '' };
    this._sources = new Sources(() => store.getSettings());
  }

  /** 双源/镜像的统一入口（测速缓存也在这里，多个组件共用一份） */
  get sources() {
    return this._sources;
  }

  /** 缓存指纹：引擎文件与加速驱动任一变化就换 key */
  _envKey(exe) {
    const aehd = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'drivers', 'aehd.sys');
    return [
      String(exe || '').replace(/\\/g, '/').toLowerCase(),
      statKey(exe),
      statKey(aehd),
      fs.existsSync('C:\\Windows\\System32\\WinHvPlatform.dll') ? '1' : '0',
    ].join('|');
  }

  envCacheGet(exe) {
    try {
      const j = JSON.parse(fs.readFileSync(envCacheFile(), 'utf8'));
      if (!j || j.key !== this._envKey(exe)) return null;
      return j;
    } catch (_) { return null; }
  }

  envCacheSet(exe, patch) {
    try {
      const key = this._envKey(exe);
      let cur = {};
      try { cur = JSON.parse(fs.readFileSync(envCacheFile(), 'utf8')) || {}; } catch (_) { /* 首次 */ }
      const base = cur.key === key ? cur : { key, version: null, accel: null, accelAt: 0 };
      const next = { ...base, ...patch, key, at: Date.now() };
      fs.mkdirSync(path.dirname(envCacheFile()), { recursive: true });
      fs.writeFileSync(envCacheFile(), JSON.stringify(next));
    } catch (_) { /* 缓存写不进去不影响主流程 */ }
  }

  /** 开机失败（加速/镜像类问题）时调用：下次启动重新探测，避免一直用错的结论 */
  invalidateEnvCache() {
    this._cache = { adbVersion: '', qemuVersion: '' };
    try { fs.rmSync(envCacheFile(), { force: true }); } catch (_) { /* ignore */ }
  }

  // ---------------- 路径 ----------------

  get root() {
    const r = store.getSettings().runtime.dir;
    return r && r.trim() ? r : path.join(store.DATA_DIR, 'runtime');
  }

  paths() {
    const root = this.root;
    const sysTag = DEFAULT_SYSIMG.tag;
    const sysApi = DEFAULT_SYSIMG.api;
    const sysAbi = DEFAULT_SYSIMG.abi;
    // 运行时目录可写吗？
    // 商店（MSIX）版把 emulator / platform-tools / system-images 直接放在安装包
    // 里（C:\Program Files\WindowsApps\...），该目录是只读的：
    //   - 就地展开 .img.xz、建 _tmp、建 qemu/ 都会失败；
    //   - 但可执行文件从包里跑是允许的（而且这样才有包身份，%APPDATA% 虚拟化
    //     视图才能和父进程一致）。
    // 所以「能执行」和「可写」要分开：可执行路径继续指向包内，可写的数据
    // （镜像展开目录 / AVD / 临时目录）全部改到用户数据目录。
    const rootWritable = provisionDirWritable(root);
    // AVD（含用户数据、已装应用、quickboot 快照）必须落在可写且不会被清理的地方。
    // 单文件发行版的运行时是随包解压到临时目录的，把 AVD 放进去等于每次退出都丢应用。
    // 只要运行时目录不在 %APPDATA% 里，就把 AVD 固定指到用户数据目录。
    // 另外：允许在设置里单独指定「安卓数据目录」——它才是真正吃盘的地方
    // （6~24GB 数据分区 + 2~3GB 快照），只挪运行时、不挪它，C 盘一样会满。
    const explicitAvd = String(store.getSettings().runtime.avdDir || '').trim();
    const writable = explicitAvd || path.join(store.DATA_DIR, 'avd');
    const insideData = root.toLowerCase().startsWith(store.DATA_DIR.toLowerCase());
    // 系统镜像放哪儿：**运行时目录优先**。
    // 之前的顺序是「用户数据目录优先」，后果是——用户把运行时目录改到 D 盘省 C 盘空间，
    // 1.4GB 的整包解到 D 盘以后，materializeImages 又把 3.3GB 的 system.img 展开回
    // C://Users//...//AppData//Roaming//windroid//system-images，C 盘照样被吃掉，而且
    // 同一套镜像在两处各存一份（实测 1.2GB + 3.3GB 并存）。
    // 现在：运行时目录里已经有 system-images（整包解压的产物）就用它；
    // 没有才回退到用户数据目录（老版本、单文件发行版都是这种布局）。
    const rootImg = path.join(root, 'system-images');
    const dataImg = path.join(store.DATA_DIR, 'system-images');
    // 三种情况：
    //  1) 运行时目录里已经有镜像（整包解压的产物）→ 用它的；
    //  2) 老用户/单文件发行版把镜像放在用户数据目录 → 用那里的；
    //  3) 全新安装（两处都没有）→ 落在运行时目录，因为用户数据目录可能是被
    //     重定向过的临时目录（CI 组装运行时就是这种情况，写歪会直接校验失败）。
    //  4) 运行时目录只读（MSIX 包内）→ 必须落到用户数据目录，否则 .img.xz 展不开。
    //
    // 另外（0.6.0 修复）：优先选「已经展开好的镜像」那一处。之前只要运行时目录里
    // 有 system-images（哪怕只有 .img.xz）就选它，结果用户数据目录里明明有一份
    // 3.1GB 可用的 system.img，却还每次去解压缩包 —— 压缩包一旦截断（0.5.9 就是
    // 这样），解压必然失败，表现为「装完什么应用都打不开」。
    // 现在：谁能直接用就用谁，都不完整时才选下载/解压的落点。
    const expandedImgDir = (base) => path.join(base, `android-${sysApi}`, sysTag, sysAbi, 'system.img');
    const hasExpanded = (base) => {
      try { return fs.statSync(expandedImgDir(base)).size > 100 * 1024 * 1024; } catch (_) { return false; }
    };
    let sysRoot;
    if (!rootWritable) sysRoot = dataImg;
    else if (hasExpanded(rootImg)) sysRoot = rootImg;
    else if (hasExpanded(dataImg)) sysRoot = dataImg;
    else if (fs.existsSync(rootImg)) sysRoot = rootImg;
    else if (fs.existsSync(dataImg)) sysRoot = dataImg;
    else sysRoot = rootImg;
    return {
      root,
      // 只有可写时才把临时目录/辅助目录放在 root 下，否则一律改用数据目录
      writeRoot: rootWritable ? root : path.join(store.DATA_DIR, 'runtime'),
      qemuDir: path.join(root, 'qemu'),
      qemuExe: path.join(root, 'qemu', 'qemu-system-x86_64.exe'),
      qemuImg: path.join(root, 'qemu', 'qemu-img.exe'),
      adbDir: path.join(root, 'platform-tools'),
      adbExe: path.join(root, 'platform-tools', 'adb.exe'),
      // emulator 运行时（Google 官方）：root 同时充当 ANDROID_SDK_ROOT
      emulatorDir: path.join(root, 'emulator'),
      emulatorExe: path.join(root, 'emulator', 'emulator.exe'),
      sysImgRoot: sysRoot,
      sysImgDir: path.join(sysRoot, `android-${sysApi}`, sysTag, sysAbi),
      avdHome: insideData ? path.join(root, 'avd') : writable,
      aehdDir: path.join(rootWritable ? root : path.join(store.DATA_DIR, 'runtime'), 'aehd'),
      imagesDir: path.join(rootWritable ? root : path.join(store.DATA_DIR, 'runtime'), 'images'),
      iso: path.join(root, 'images', 'android-x86.iso'),
      disk: path.join(root, 'images', 'android.qcow2'),
      tmp: path.join(rootWritable ? root : path.join(store.DATA_DIR, 'runtime'), '_tmp'),
      rootWritable,
      sysTag, sysApi, sysAbi,
    };
  }

  ensureDirs() {
    const p = this.paths();
    for (const d of [p.root, p.qemuDir, p.adbDir, p.imagesDir, p.tmp, p.avdHome]) {
      // 逐个容错：商店（MSIX）版的 p.root 在只读的安装包里，建不出来也正常，
      // 可写目录已经全部改道到用户数据目录（见 paths()）。一个建不出来不该
      // 让整条启动路径抛错。
      try { fs.mkdirSync(d, { recursive: true }); } catch (_) { /* 只读/被占用都跳过 */ }
    }
    return p;
  }

  /**
   * 磁盘守卫：在下载 / 解压一份大体积组件之前，先确认目标盘有足够可用空间。
   * 否则会下到一半把系统盘撑爆，或解压阶段直接失败（且残留半截文件）。
   * 预留 1GB 缓冲：模拟器/镜像解压后还有快照、用户数据分区会持续膨胀。
   * @param {string} component 组件名（决定所需空间估算）
   * @param {string} targetDir 写入目录（据此定位所在盘）
   */
  async guardDisk(component, targetDir) {
    const need = {
      adb: 64, emulator: 600, sysimg: 1800, playimg: 1800, qemu: 320, iso: 1100, aehd: 64,
      // 运行时整包：1.5GB 压缩包 + 展开后 ~3.3GB 镜像，峰值同时存在
      runtime: 5000,
    }[component] || 512; // MB
    const buf = 1024; // 额外预留 1GB（快照 / 数据分区 / 解压中间文件）
    const dir = targetDir || this.root;
    const free = doctor.freeDiskMB(dir);
    if (free && free < need + buf) {
      throw new Error(
        `目标磁盘空间不足：该组件约需 ${need + buf} MB，但「${dir}」所在盘仅剩 ${free} MB。\n`
        + '建议：把「运行时数据目录」改到空间更大的盘（设置 → 系统集成 → 运行时数据目录 → 浏览），'
        + '或先清理磁盘 / 卸载不用的应用后再试。',
      );
    }
    return free;
  }

  // ---------------- 环境检查 ----------------

  async hypervisor() {
    if (this._hypervisor !== null) return this._hypervisor;
    if (!IS_WIN) { this._hypervisor = { whpx: false, note: t('provision.hv.notWindows') }; return this._hypervisor; }
    // 只做毫秒级的文件检查。真正"WHPX 是否可用"由 emulator -accel-check 给出权威答案，
    // 避免在这里拉起 PowerShell（冷启动 1-2 秒）拖慢每次状态轮询。
    const dll = fs.existsSync('C:\\Windows\\System32\\WinHvPlatform.dll');
    this._hypervisor = {
      whpx: false,          // 由 emulatorAccel() 覆盖为真实值
      dll,
      hypervisorPresent: false,
      note: dll
        ? t('provision.hv.present')
        : t('provision.hv.missing'),
    };
    return this._hypervisor;
  }

  /** 安装/解压之后必须调：否则 30 秒缓存里还是解压前那个「跑不起来」的结论，
   *  新解出来的 adb.exe 一次都不会被真正跑——下载明明成功了也照样报错。
   *  这就是 v0.6.11 之前「重试也没用」的一个真因：每次重试都在 30 秒窗口内，
   *  拿到的全是缓存里的旧失败。 */
  invalidateAdbCache() {
    this._adbCache = null;
    this._cache.adbVersion = '';
  }

  async adbVersion({ fresh = false } = {}) {
    // 30s 缓存，避免状态轮询频繁拉起外部进程
    if (!fresh && this._adbCache && Date.now() - this._adbCache.at < 30000) return this._adbCache.value;
    const { adbExe, adbDir } = this.paths();
    const candidates = [adbExe, path.join(this.appRoot, 'tools', 'platform-tools', 'adb.exe')];
    if (this._verifyOnly) {
      for (const c of candidates) {
        try {
          if (fs.statSync(c).size > 0) {
            const v = { ok: true, path: c, version: 'assembled' };
            this._adbCache = { at: Date.now(), value: v };
            return v;
          }
        } catch (_) { /* 下一个候选 */ }
      }
    }
    let lastProbe = null;
    for (const c of candidates) {
      // eslint-disable-next-line no-await-in-loop
      const probe = await probeExecutable(c, ['version'], { timeout: 10000, dlls: ['AdbWinApi.dll', 'AdbWinUsbApi.dll'] });
      lastProbe = { ...probe, path: c };
      if (!probe.ok) continue;
      const m = /version\s+([\d.]+)/i.exec(probe.stdout);
      if (!m) {
        lastProbe = { ok: false, reason: 'no-version', detail: `adb.exe 跑起来了，但输出里没有版本号（文件可能不对）：${String(probe.stdout || '').trim().slice(0, 120)}`, path: c };
        continue;
      }
      const v = { ok: true, path: c, version: m[1] };
      this._adbCache = { at: Date.now(), value: v };
      return v;
    }
    const v = { ok: false, path: '', version: '', reason: lastProbe ? lastProbe.reason : 'missing', detail: lastProbe ? lastProbe.detail : '找不到 adb.exe' };
    this._adbCache = { at: Date.now(), value: v };
    return this._adbCache.value;
  }

  async qemuVersion() {
    if (this._qemuCache && Date.now() - this._qemuCache.at < 30000) return this._qemuCache.value;
    const p = this.paths();
    const candidates = [
      p.qemuExe,
      store.getSettings().runtime.qemuPath,
      'C:\\Program Files\\qemu\\qemu-system-x86_64.exe',   // winget 默认安装位置
      path.join(this.appRoot, 'engine', 'qemu', 'qemu-system-x86_64.exe'),
    ].filter(Boolean);
    for (const c of candidates) {
      if (!fs.existsSync(c)) continue;
      const r = await run(c, ['--version'], { timeout: 15000 });
      if (r.ok || r.stdout) {
        const m = /QEMU emulator version\s+(\S+)/i.exec(r.stdout);
        const v = { ok: true, path: c, version: m ? m[1] : (r.stdout || '').split('\n')[0].trim() };
        this._qemuCache = { at: Date.now(), value: v };
        return v;
      }
    }
    this._qemuCache = { at: Date.now(), value: { ok: false, path: '', version: '' } };
    return this._qemuCache.value;
  }

  /** 校验 ISO9660 主卷描述符（偏移 0x8001 处的 "CD001"），防止把错误页/半截文件当镜像 */
  inspectIso(file) {
    const size = fileSize(file);
    if (!size) return { ok: false, iso9660: false, size: 0, reason: '未下载' };
    let magic = '';
    try {
      const fd = fs.openSync(file, 'r');
      const b = Buffer.alloc(5);
      fs.readSync(fd, b, 0, 5, 0x8001);
      fs.closeSync(fd);
      magic = b.toString('latin1');
    } catch (_) { /* ignore */ }

    const iso9660 = magic === 'CD001';
    // 用户导入的 raw/已装磁盘镜像不含 ISO 引导区，按尺寸放行
    const rawImage = !iso9660 && /\.(img|raw|qcow2)$/i.test(file) && size > MIN_SIZE.iso;
    const ok = size > MIN_SIZE.iso && (iso9660 || rawImage);

    let reason = '';
    if (!ok) {
      reason = size <= MIN_SIZE.iso
        ? `文件只有 ${(size / 1048576).toFixed(1)}MB，下载未完成`
        : '文件不是有效的 ISO9660 镜像（可能是下载到错误页或文件已损坏）';
    }
    return { ok, iso9660, rawImage, size, reason, magic };
  }

  /** Google 环境开关：默认开（带 Play 商店）；关掉就用纯净 AOSP 镜像。 */
  googleEnvEnabled() {
    try {
      const s = store.getSettings();
      return !(s && s.engine && s.engine.googleEnv === false);
    } catch (_) { return true; }
  }

  async checkEnv() {
    const p = this.ensureDirs();
    const s = store.getSettings();
    const [adb, qemu, hv, emulator, accel] = await Promise.all([
      this.adbVersion(), this.qemuVersion(), this.hypervisor(),
      this.emulatorVersion(), this.emulatorAccel(),
    ]);

    const isoPath = s.runtime.isoPath || p.iso;
    const diskPath = s.runtime.diskPath || p.disk;
    const iso = this.inspectIso(isoPath);
    const diskSize = fileSize(diskPath);
    const sysimg = this.systemImageInfo();

    // 完整版（内置运行时）只带一份 API 34 镜像；Google 环境开着是 Play 镜像，
    // 关掉是纯净 AOSP 镜像。判定「装没装」只看当前开关对应的那一份。
    const playImage = this.playImageInfo();
    const aospImage = this.aospImageInfo();
    const googleOn = this.googleEnvEnabled();
    const activeImage = googleOn ? playImage : aospImage;
    const compatReady = playImage.ok;
    const activeReady = activeImage.ok;
    const emulatorReady = emulator.ok && (sysimg.ok || activeReady);
    const qemuReady = qemu.ok && diskSize > MIN_SIZE.disk;
    // 包内带来的是 .xz/.gz：镜像「在」，只是还没展开。上层据此判断
    // 「要不要联网下载」—— 有镜像就绝不下载，只展开。
    const needsExtract = !!(sysimg.compressed || (activeReady && activeImage.compressed));

    return {
      adb: { ...adb, required: true },
      emulator: { ...emulator, required: true, note: emulator.ok ? emulator.version : '未安装' },
      sysimg: {
        ok: sysimg.ok || activeReady,
        dir: sysimg.dir,
        size: sysimg.ok ? sysimg.size : (activeReady ? activeImage.size : 0),
        api: sysimg.ok ? sysimg.api : (activeReady ? activeImage.api : sysimg.api),
        compressed: needsExtract,
        required: false,
        note: sysimg.ok
          ? `Android ${sysimg.api}（${(sysimg.size / 1073741824).toFixed(2)} GB${sysimg.compressed ? '，包内压缩版，首次启动自动展开' : ''}）`
          : (activeReady
            ? `Android ${activeImage.api}（${googleOn ? 'Google Play 镜像' : '纯净 AOSP 镜像'}${activeImage.compressed ? '，包内压缩版，首次启动自动展开' : ''}）`
            : (sysimg.note || '未下载')),
      },
      // true = 镜像就在本地（包内），只需展开一次；上层据此**禁止**任何联网下载
      needsExtract,
      playImage,
      aospImage,
      googleEnv: googleOn,
      accel,
      qemu: { ...qemu, required: false },
      iso: {
        ok: iso.ok,
        path: isoPath,
        size: iso.size,
        iso9660: iso.iso9660,
        required: false,
        note: iso.size ? `${(iso.size / 1073741824).toFixed(2)} GB` : '未下载',
        reason: iso.reason,
      },
      disk: {
        ok: diskSize > MIN_SIZE.disk,
        path: diskPath,
        size: diskSize,
        required: false,
        note: diskSize ? `${(diskSize / 1073741824).toFixed(2)} GB` : '尚未创建',
      },
      hypervisor: hv,
      ready: !!(adb.ok && (emulatorReady || qemuReady)),
      engine: emulatorReady ? 'emulator' : (qemuReady ? 'qemu' : 'none'),
      paths: p,
    };
  }

  // ---------------- adb ----------------

  async installAdb(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('adb', p.root);
    // v0.6.12：先把旧结论清掉——checkEnv() 在下载前探过一次（文件还不存在，
    // 结论是失败），30 秒缓存不清理的话，解压完这次探查直接返回旧失败，
    // 新文件一次都没被跑过就报「无法运行」。
    this.invalidateAdbCache();
    // 先停掉占着旧 adb.exe 的进程再解压：正在运行的 adb server / 模拟器不先停，
    // 写 adb.exe 那一步就会 EBUSY。以前只在解压重试时才停，等于先撞墙再处理。
    await this._stopLockingProcesses().catch(() => {});
    const zipPath = path.join(p.tmp, 'platform-tools.zip');
    onProgress({ stage: 'download', message: '下载 Android platform-tools（约 8MB）…', percent: 2 });

    // v0.6.13: 走 _downloadUrls，国内镜像候选（见 sources.js 的 GOOGLE_MIRRORS）
    // 才能生效；单 Google 源 + retries 2 在国内经常中途断开。失败时不再赖杀毒软件。
    let adbDownloaded = false;
    let adbDlErr = null;
    try {
      await downloadAny(this._downloadUrls(SOURCES.adb[0]), zipPath, {
        retries: 3,
        onProgress: (pr) => onProgress({
          stage: 'download',
          message: `下载 adb… ${(pr.got / 1048576).toFixed(1)}MB / ${(pr.total / 1048576).toFixed(1)}MB`,
          percent: pr.percent,
          speed: pr.speed,
        }),
      });
      adbDownloaded = true;
    } catch (e) {
      adbDlErr = e;
    }
    if (!adbDownloaded) {
      throw new Error(`adb 下载失败：${adbDlErr ? adbDlErr.message : '未知错误'}。国内到 Google 下载服务器（dl.google.com）的网络经常中途断开，不是杀毒软件的问题；建议直接用完整版 WinDroid（已内置运行时，不用下载），或换个网络再点重新下载。`);
    }

    assertComplete(zipPath, MIN_SIZE.adb, 'adb 安装包');
    // 解压前先验包：包里必须有 adb.exe + 两个 DLL，缺一个都说明包不完整
    // （下载被截断/被中间层换了内容），解了也是白解。以前这里不验，缺 DLL
    // 的包解完才在「adb 无法运行」那一步露馅，还赖给杀毒软件。
    verifyPlatformToolsZip(zipPath);

    onProgress({ stage: 'extract', message: '解压 adb…', percent: 92 });
    await this.extractZip(zipPath, p.root);

    // 落盘再验一次：adb.exe 和 DLL 必须真的在磁盘上、大小正常。
    const diskCheck = checkPlatformToolsOnDisk(p.adbDir);
    if (!diskCheck.ok) {
      discardPartial(zipPath);
      throw new Error(`adb 解压后不完整：${diskCheck.detail}。安装包可能下载不完整，请点重新下载（会重新拉一遍安装包）。`);
    }
    this.invalidateAdbCache();
    const v = await this.adbVersion({ fresh: true });
    if (!v.ok) throw new Error(`adb 解压后无法运行：${v.detail || '未知原因'}。`);

    fs.rmSync(zipPath, { force: true });
    store.saveSettings({ adbPath: v.path });
    this._cache.adbVersion = v.version;
    onProgress({ stage: 'done', message: `adb ${v.version} 就绪`, percent: 100 });
    return v;
  }

  /**
   * 用自带的 ZIP 解析器解压（避免依赖系统解压工具）
   * 大条目（GB 级 system.img）走流式，小条目整块读，避免撞 Node 的单 Buffer 上限。
   */
  // ---------------- 本项目 GitHub 的运行时整包（轻量版） ----------------

  async _fetchJson(url) {
    const text = await this._fetchText(url).catch(() => '');
    try { return JSON.parse(text); } catch (_) { return null; }
  }

  /**
   * 解析「运行时整包」的下载地址。
   * 资产名约定：WinDroid-runtime-<tag>.zip（由 .github/workflows/release.yml 产出，
   * 内容就是 build/runtime 的那一套：emulator/ + platform-tools/ + aehd/ + system-images/）。
   * GitHub 与 Gitee 两边都扫一遍，取版本号最高的那个；找不到就抛错，让上层退回
   * Google 官方分组件下载。
   */
  async resolveRuntimePack() {
    const custom = String(store.getSettings().runtime.runtimePackUrl || '').trim();
    if (custom) return { url: absUrl(custom), name: path.basename(custom.split('?')[0]), size: 0, tag: 'custom' };
    if (this._cache.pack) return this._cache.pack;

    const pref = String(store.getSettings().runtime.sourcePreference || 'auto');
    const apis = [];
    if (pref !== 'gitee') apis.push({ api: SOURCES.ghReleaseApi, page: SOURCES.ghReleasePage, name: 'GitHub' });
    if (pref !== 'github') apis.push({ api: SOURCES.giteeReleaseApi, page: SOURCES.giteeReleasePage, name: 'Gitee' });

    // 并发问两边；任何一个失败都不影响另一个
    const lists = await Promise.all(apis.map(async (a) => {
      const j = await this._fetchJson(`${a.api}?per_page=15`).catch(() => null);
      return { ...a, list: Array.isArray(j) ? j : null };
    }));

    const cands = [];
    for (const item of lists) {
      if (!item.list) continue;
      for (const rel of item.list) {
        if (!rel || rel.draft) continue;
        const hit = (rel.assets || []).find((x) => /^(WinDroid|WinDroid)-runtime-.*\.zip$/i.test(x.name || ''));
        if (!hit) continue;
        cands.push({
          url: hit.browser_download_url || hit.url,
          name: hit.name,
          size: hit.size || 0,
          tag: String(rel.tag_name || rel.name || '').replace(/^v/i, ''),
          page: rel.html_url || item.page,
          from: item.name,
        });
      }
    }
    if (!cands.length) {
      const errs = lists.filter((x) => !x.list).map((x) => `${x.name} 不可达`).join('、');
      throw new Error(`两个源上都没有运行时整包${errs ? `（${errs}）` : ''}`);
    }
    cands.sort((a, b) => cmpVer(b.tag, a.tag));
    this._cache.pack = cands[0];
    return this._cache.pack;
  }

  /**
   * 轻量版一键部署：从本项目 GitHub 下载运行时整包并解压。
   * 系统镜像在包里是 .xz，首次开机时由 materializeImages() 展开（只做一次）。
   */
  async installRuntimePack(onProgress = () => {}) {
    const p = this.ensureDirs();
    // 先给一条进度：找版本 + 测速这一段没有字节数，不给提示用户会以为「卡死了」。
    onProgress({ stage: 'download', message: '正在获取运行时版本信息…', percent: 1 });
    const pack = await this.resolveRuntimePack();
    await this.guardDisk('runtime', p.root);
    const zip = path.join(p.tmp, 'runtime-pack.zip');
    const total = pack.size || 0;
    const s = store.getSettings().runtime || {};
    const conn = Math.max(1, Math.min(16, Number(s.downloadConnections) || 8));

    onProgress({ stage: 'download', message: `正在挑选最快的下载源（${pack.from || 'GitHub'} · ${pack.tag}）…`, percent: 1 });
    // 候选 = 源站 + 镜像前缀。先各下一个 128KB 实测速度再决定用哪个：
    // 「按域名猜」在实测里经常错 —— 同一个地址上午 30KB/s、晚上 5MB/s。
    const urls = await this.sources
      .rank(this._downloadUrls(pack.url), { onProgress: (pp) => onProgress({ stage: 'download', message: pp.message, percent: 1 }) })
      .catch(() => this._downloadUrls(pack.url));

    onProgress({ stage: 'download', message: `下载运行时（约 1.5 GB，只需一次，${conn} 线程）…`, percent: 2 });
    // 分块并行（8 线程）比单流快得多：GitHub 对单连接限速很常见，单流实测只有
    // 一两百 KB/s，8 线程能跑满本地带宽。中途断掉会退回单流续传。
    await downloadMulti(urls, zip, {
      connections: conn,
      onProgress: (pr) => {
        const pct = pr.percent != null ? pr.percent : (total ? Math.round((pr.got / total) * 100) : 0);
        const mb = `${(pr.got / 1048576).toFixed(1)} MB${total ? ` / ${(total / 1048576).toFixed(1)} MB` : ''}`;
        const sp = Number(pr.speed) > 0 ? ` · ${(pr.speed / 1048576).toFixed(2)} MB/s` : '';
        const eta = Number(pr.eta) > 0 ? ` · 剩余约 ${Math.ceil(pr.eta / 60)} 分钟` : '';
        onProgress({
          stage: 'download',
          message: `下载运行时 ${mb}${sp}${eta}`,
          percent: Math.max(1, Math.min(90, Math.round(pct * 0.9))),
          speed: pr.speed,
        });
      },
    });
    assertComplete(zip, 200 * 1024 * 1024, '运行时整包');

    onProgress({ stage: 'extract', message: '解压运行时（约 1 分钟）…', percent: 91 });
    await this.extractZip(zip, p.root, {
      onEntry: (name, done, all) => {
        if (done % 50 === 0) {
          onProgress({ stage: 'extract', percent: Math.min(99, 91 + Math.round((done / all) * 8)), message: `解压 ${done}/${all}` });
        }
      },
    });
    try {
      fs.writeFileSync(path.join(p.root, '.runtime-pack.json'), JSON.stringify({
        name: pack.name, tag: pack.tag, at: new Date().toISOString(), from: pack.url,
      }));
      fs.rmSync(zip, { force: true });
    } catch (_) { /* 标记写不进去不影响使用 */ }

    // 整包里的 system.img 是 .xz 压缩的（和完整版安装包一致）。这里立刻展开，
    // 否则紧接着 checkEnv() 会认为「没装系统镜像」，又去 Google 下一套 1.4 GB。
    // 展开失败必须让部署失败并带上原因：旧版这里 catch 成 0，用户看到进度
    // 停在 99% 之后又跳回「改用官方源补齐」，白下一套 1.4GB。
    onProgress({ stage: 'extract', message: '展开系统镜像（约 1 分钟，只需一次）…', percent: 99 });
    await this.materializeImages((m) => onProgress({ stage: 'extract', message: m, percent: 99 }));

    onProgress({ stage: 'done', message: '运行时已就绪', percent: 100 });
    return { ok: true, name: pack.name, tag: pack.tag };
  }

  /**
   * 下载地址候选：直连优先，其次镜像前缀。
   * 走 Sources 统一处理，好处是「自动镜像（ghfast / gh-proxy）」与用户自定义前缀
   * 只在一个地方维护，且能和多线程下载共用同一份测速缓存。
   */
  _downloadUrls(url) {
    return this.sources.candidates(url);
  }

  async extractZip(zipPath, destDir, opts = {}) {
    // 大包（emulator / 系统镜像）走文件版：不把 1.5GB zip 整包读进内存，
    // 低内存机器也能稳定解压；小包沿用内存版，速度更快。
    const big = fileSize(zipPath) > 64 * 1024 * 1024;
    const STREAM_THRESHOLD = 64 * 1024 * 1024;
    // v0.6.11：Windows 上正在运行的 exe 无法被覆盖写。adb.exe 被模拟器 /
    // adb server 占着时，解压 platform-tools 会在写 adb.exe 那一步报 EBUSY，
    // 以前这个原始报错直接丢给用户（还带着 %APPDATA%\apkstart 的老路径）。
    // 现在：锁文件错误才重试（最多 3 轮），每轮先停掉占着文件的进程、等句柄释放；
    // 其它错误（磁盘满、包损坏）重试也没用，直接抛。3 轮都失败时抛大白话，
    // 不带原始路径、不带 EBUSY。
    let lastErr = null;
    for (let attempt = 0; attempt < 3; attempt += 1) {
      if (attempt > 0) {
        try {
          // eslint-disable-next-line no-await-in-loop
          await this._stopLockingProcesses();
        } catch (_) { /* 停不掉也不在这里抛错，下一轮照常试 */ }
        // eslint-disable-next-line no-await-in-loop
        await new Promise((r) => setTimeout(r, 1000 * attempt));
      }
      try {
        const zip = big ? new ZipFile(zipPath) : new ZipArchive(fs.readFileSync(zipPath));
        const total = zip.names().length;
        let done = 0;
        try {
          for (const name of zip.names()) {
            // zip-slip 守卫（issue #2 P0-4）：运行时包来自网络，条目名不可信。
            // 目录条目和文件条目都必须是 destDir 内的合法相对路径。
            const target = resolveZipEntry(destDir, name);
            if (!target) {
              if (opts.onUnsafeEntry) opts.onUnsafeEntry(name);
              continue;
            }
            if (name.endsWith('/')) {
              fs.mkdirSync(target, { recursive: true });
              continue;
            }
            fs.mkdirSync(path.dirname(target), { recursive: true });
            const e = zip.entries.get(name);
            if (e.uncompSize > STREAM_THRESHOLD) {
              // eslint-disable-next-line no-await-in-loop
              await zip.pipeTo(name, fs.createWriteStream(target));
            } else {
              fs.writeFileSync(target, zip.read(name));
            }
            done += 1;
            if (opts.onEntry) opts.onEntry(name, done, total);
          }
        } finally {
          if (zip.close) zip.close();
        }
        return destDir;
      } catch (e) {
        lastErr = e;
        // 只有「文件被占着」才值得重试；磁盘满、包损坏、路径非法重试也没用。
        if (!isLockError(e) || attempt === 2) break;
      }
    }
    if (isLockError(lastErr)) {
      throw new Error('文件正被占用，替换失败：请先关掉 WinDroid 里正在运行的应用（任务栏里的模拟器窗口也要关掉），等几秒再点一次重试。如果刚关掉还报错，可能是 adb 后台进程没退干净，重启一次电脑再试。');
    }
    throw lastErr;
  }

  /**
   * 覆盖运行中的 exe 之前，先把可能占着它的进程停掉。
   *
   * 顺序：先让 adb server 自己退出（kill-server），再按进程名强杀残留的
   * adb / emulator / qemu；杀完等 1.2 秒让文件句柄释放。
   * 全部 best-effort：杀不掉也不在这里抛错，解压重试 + 大白话报错会兜底。
   * 注意：这会把正在运行的模拟器一起停掉 —— 但不这样做就永远换不上去
   * （Windows 不允许覆盖正在运行的 exe），两害取其轻。
   */
  async _stopLockingProcesses() {
    if (process.platform !== 'win32') return;
    const run = (cmd, args, timeout) => new Promise((resolve) => {
      try {
        execFile(cmd, args, { timeout, windowsHide: true }, () => resolve());
      } catch (_) { resolve(); }
    });
    // 1) adb server 自己退出：它常驻后台，占着 adb.exe 的文件句柄。
    try {
      const adbExe = this.paths().adbExe;
      if (adbExe) await run(adbExe, ['kill-server'], 8000);
    } catch (_) { /* adb 还没装好时 paths() 也可能抛错，跳过 */ }
    // 2) 按名强杀：模拟器 / qemu / 残留的 adb 进程。
    for (const img of ['adb.exe', 'emulator.exe', 'qemu-system-x86_64.exe']) {
      // eslint-disable-next-line no-await-in-loop
      await run('taskkill', ['/IM', img, '/F'], 8000);
    }
    await new Promise((r) => setTimeout(r, 1200));
  }

  // ---------------- Emulator（Google 官方运行时） ----------------

  /** 抓取一段 XML 文本（带大小上限，索引文件约 400KB） */
  async _fetchText(url, limit = 2 * 1024 * 1024) {
    const { openStream } = require('./download');
    const res = await openStream(url);
    // issue #2 P1-1：超限时 destroy() 既不发 'end'、错误又没被兜住时，
    // 这个 Promise 永远不 settle，部署向导就永久卡在「正在解析索引」。
    // 用一次性 settle 门闩 + 硬超时，任何路径都只结算一次。
    return new Promise((resolve) => {
      let d = '';
      let done = false;
      const finish = () => {
        if (done) return;
        done = true;
        clearTimeout(timer);
        resolve(d);
      };
      const timer = setTimeout(() => { try { res.destroy(); } catch (_) {} finish(); }, 30000);
      res.on('data', (c) => {
        if (done) return;
        d += c;
        if (d.length > limit) {
          d = '';                       // 超出上限的内容不可用，别把半截索引当完整
          try { res.destroy(); } catch (_) {}
          finish();
        }
      });
      res.on('end', finish);
      res.on('close', finish);
      res.on('error', finish);
    });
  }

  /** 从 SDK 索引里动态解析最新的 Windows emulator 包地址 */
  async resolveEmulatorUrl() {
    const cached = store.getSettings().runtime.emulatorUrl;
    if (cached && cached.trim()) return absUrl(cached);
    if (this._cache.emulatorUrl) return this._cache.emulatorUrl;
    try {
      const xml = await this._fetchText(SOURCES.sdkIndex);
      const block = /<remotePackage path="emulator"[\s\S]*?<\/remotePackage>/.exec(xml);
      if (block) {
        const base = baseOf(SOURCES.sdkIndex);
        const urls = [...block[0].matchAll(/<url>([^<]+)<\/url>/g)].map((m) => absUrl(m[1], base));
        const win = urls.find((u) => /windows_x64.*\.zip$/i.test(u));
        if (win) {
          this._cache.emulatorUrl = win;
          return win;
        }
      }
    } catch (_) { /* 落兜底 */ }
    this._cache.emulatorUrl = SOURCES.emulatorFallback;
    return SOURCES.emulatorFallback;
  }

  /** 从 sys-img 索引里解析默认 AOSP 系统镜像地址 */
  async resolveSysimgUrl() {
    const cached = store.getSettings().runtime.sysimgUrl;
    if (cached && cached.trim()) return absUrl(cached, baseOf(SOURCES.sysImgIndexes[0]));
    if (this._cache.sysimgUrl) return this._cache.sysimgUrl;
    const want = `system-images;android-${DEFAULT_SYSIMG.api};${DEFAULT_SYSIMG.tag};${DEFAULT_SYSIMG.abi}`;
    for (const idx of [SOURCES.playImgIndex, ...SOURCES.sysImgIndexes]) {
      try {
        // eslint-disable-next-line no-await-in-loop
        const xml = await this._fetchText(idx);
        const re = new RegExp(`<remotePackage path="${want.replace(/[;]/g, ';')}"[\\s\\S]*?</remotePackage>`);
        const block = re.exec(xml);
        if (block) {
          const base = baseOf(idx);
          const urls = [...block[0].matchAll(/<url>([^<]+)<\/url>/g)].map((m) => absUrl(m[1], base))
            .filter((u) => /x86_64.*\.zip$/i.test(u));
          if (urls.length) {
            this._cache.sysimgUrl = urls[urls.length - 1];
            return this._cache.sysimgUrl;
          }
        }
      } catch (_) { /* 换下一个索引 */ }
    }
    this._cache.sysimgUrl = SOURCES.sysimgFallback;
    return SOURCES.sysimgFallback;
  }

  async emulatorVersion() {
    if (this._cache.emulatorVersion && this._cache.emulatorVerAt && Date.now() - this._cache.emulatorVerAt < 30000) {
      return this._cache.emulatorVersion;
    }
    const p = this.paths();
    const candidates = [p.emulatorExe, path.join(this.appRoot, 'engine', 'emulator', 'emulator.exe')];
    if (this._verifyOnly) {
      for (const c of candidates) {
        try {
          if (fs.statSync(c).size > 0) {
            const v = { ok: true, path: c, version: 'assembled' };
            this._cache.emulatorVersion = v;
            this._cache.emulatorVerAt = Date.now();
            return v;
          }
        } catch (_) { /* 下一个候选 */ }
      }
      return { ok: false, path: '', version: '' };
    }
    for (const c of candidates) {
      if (!fs.existsSync(c)) continue;
      // 上一次会话探测过、且引擎文件没变：直接用落盘结果（省掉一次 1s+ 的进程拉起）
      const cached = this.envCacheGet(c);
      if (cached && cached.version && cached.version.ok && Date.now() - (cached.at || 0) < ENV_CACHE_TTL) {
        this._cache.emulatorVersion = cached.version;
        this._cache.emulatorVerAt = Date.now();
        return cached.version;
      }
      // eslint-disable-next-line no-await-in-loop
      const r = await run(c, ['-version'], { timeout: 20000 });
      const text = `${r.stdout}${r.stderr}`;
      const m = /Android emulator version\s+([\d.]+)/i.exec(text);
      if (m) {
        this._cache.emulatorVersion = { ok: true, path: c, version: m[1] };
        this._cache.emulatorVerAt = Date.now();
        this.envCacheSet(c, { version: this._cache.emulatorVersion });
        return this._cache.emulatorVersion;
      }
    }
    return { ok: false, path: '', version: '' };
  }

  /**
   * 首次启动把随包带来的压缩镜像展开到用户目录（只做一次）。
   * 单文件发行版里 system.img 是 .gz（3.1GB→580MB 左右），不展开模拟器没法用。
   * 展开到 %APPDATA% 而不是包里：便携版的运行时目录每次启动都是新的临时目录，
   * 放进去等于每次开机都重解压一遍。
   */
  async materializeImages(onLog = () => {}) {
    const srcRoot = path.join(this.root, 'system-images');
    // 展开目标必须和 paths().sysImgRoot 用同一套规则，否则会出现
    // 「整包解到 D 盘、镜像又展开回 C 盘 APPDATA」的重复占用（实测 1.2GB + 3.3GB）。
    const destRoot = this.paths().sysImgRoot;
    const jobs = [];
    const copies = []; // 压缩镜像之外的文件（kernel-ranchu / ramdisk / 未压缩 .img 等）必须一并落到展开目录
    const found = new Map(); // dest -> job（同镜像 .xz/.gz 并存时优先 .xz）
    const walk = (dir, rel = '') => {
      let entries = [];
      try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch (_) { return; }
      for (const e of entries) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) { walk(p, path.join(rel, e.name)); continue; }
        // 支持 .img.xz（LZMA2，体积比 .gz 小 ~25%）和旧的 .img.gz
        if (/\.img\.(xz|gz)$/i.test(e.name)) {
          const dest = path.join(destRoot, rel, e.name.replace(/\.img\.(xz|gz)$/i, '.img'));
          const job = { src: p, dest, xz: /\.xz$/i.test(e.name) };
          const prev = found.get(dest);
          if (!prev || (job.xz && !prev.xz)) found.set(dest, job);
        } else {
          copies.push({ src: p, dest: path.join(destRoot, rel, e.name) });
        }
      }
    };
    walk(srcRoot);
    jobs.push(...found.values());
    if (!jobs.length && !copies.length) return 0;

    // 先补齐非镜像文件（模拟器靠 kernel-ranchu 等定位/引导，缺了会报"还差系统镜像"）
    for (const c of copies) {
      try {
        if (path.resolve(c.src) === path.resolve(c.dest)) continue;   // 原地展开，无需复制
        const have = fileSize(c.dest);
        if (have > 0 && have === fileSize(c.src)) continue;
        fs.mkdirSync(path.dirname(c.dest), { recursive: true });
        fs.copyFileSync(c.src, c.dest);
      } catch (e) { onLog(`复制镜像组件失败：${e.message}`); }
    }

    let done = 0;
    const failures = [];
    for (const j of jobs) {
      const have = fileSize(j.dest);
      // 判断「已经展开过」不能只看 32MB：旧版没有 .part，被中断后可能留下
      // 几百 MB 的半截镜像，阈值一过就被当成完成，开机时炸在系统镜像损坏上。
      // 真实镜像解压后一定比压缩包大，所以「小于压缩包大小」= 必然没展开完。
      const srcSize = fileSize(j.src);
      if (have > 32 * 1024 * 1024 && (srcSize <= 0 || have >= srcSize)) continue;
      // 先解到 .part，成功后再改名：解压中途被打断（关程序 / 断电 / 磁盘满）
      // 不会留下一个「看着像已完成」的半截 system.img，否则下次会跳过展开、
      // 开机时死在镜像损坏上，用户只能删数据重来。
      const part = `${j.dest}.part`;
      try { fs.rmSync(part, { force: true }); } catch (_) { /* ignore */ }
      fs.mkdirSync(path.dirname(j.dest), { recursive: true });
      onLog(`首次启动：正在展开系统镜像 ${path.basename(j.dest)}（约 1 分钟，只需一次）`);
      try {
        // eslint-disable-next-line no-await-in-loop
        await new Promise((resolve, reject) => {
          const { pipeline, Readable } = require('stream');
          if (j.xz) {
            // LZMA2 解压：必须直接引原生绑定 index.js。
            // 包默认入口 main.js / xz.js 内部会 require('stream-polyfill.mjs')，
            // Electron 的 Node 20 不支持 require(ESM) 会抛错；而 exports 又不允许
            // 直接写 '@napi-rs/lzma/index.js'，所以用 require.resolve 定位目录后按文件路径引。
            const path0 = require('path');
            let lzmaDir;
            try {
              lzmaDir = path0.dirname(require.resolve('@napi-rs/lzma'));
            } catch (_) {
              // 打包时漏带 node_modules/@napi-rs 就会走到这里。以前直接抛
              // "Cannot find module '@napi-rs/lzma'"+一长串 require stack，
              // 用户完全看不懂，只会觉得「装完什么应用都打不开」。
              // 明确告诉他这是安装包不完整，而不是他的电脑有问题。
              const e2 = new Error('安装包不完整：缺少解压组件 @napi-rs/lzma，系统镜像无法展开。请重新下载完整版，或改用商店版。');
              e2.code = 'LZMA_MISSING';
              throw e2;
            }
            const { xz } = require(path0.join(lzmaDir, 'index.js'));
            const webIn = Readable.toWeb(fs.createReadStream(j.src));
            const webOut = xz.decompressStream(webIn);
            pipeline(Readable.fromWeb(webOut), fs.createWriteStream(part), (err) => (err ? reject(err) : resolve()));
          } else {
            pipeline(
              fs.createReadStream(j.src),
              zlib.createGunzip(),
              fs.createWriteStream(part),
              (err) => (err ? reject(err) : resolve()),
            );
          }
        });
        fs.renameSync(part, j.dest);
        done += 1;
      } catch (e) {
        try { fs.rmSync(part, { force: true }); } catch (_) { /* ignore */ }
        // 不能再静默吞掉：调用方（一键部署 / 开机）必须知道镜像没展开成功，
        // 否则会「用官方源再下一套 1.4GB」或者直接开机失败。
        failures.push(`${path.basename(j.dest)}: ${e.message}`);
        onLog(`展开镜像失败：${e.message}`);
      }
    }
    if (failures.length) {
      const err = new Error(`系统镜像展开失败（${failures.join('；')}）`);
      err.code = 'MATERIALIZE_FAILED';
      err.failed = failures;
      throw err;
    }
    return done;
  }

  /**
   * 系统镜像是否完整。
   *
   * 「完整」有两种形态：
   *   1. 已展开的 `system.img`（本地缓存 / 用户在设置里指定的运行时目录）；
   *   2. **包内带来的 `system.img.xz` / `.gz`** —— 商店（MSIX）版和完整版安装包
   *      都是这种形态，首次开机时由 materializeImages() 就地展开。
   *
   * 第 2 种必须算 ok，否则 checkEnv().ready 会是 false，autoDeploy 就会以为
   * 「用户还没下镜像」，去网上拉一套 1.5GB 的 —— 这正是「明明装完带了镜像，
   * 结果还在下载」的根因。返回值里的 compressed 标记表示「还需要展开一次」。
   */
  /**
   * 校验一个目录是否是合法的自定义系统镜像目录。
   * 需包含 system.img 与 kernel-ranchu/kernel（Android SDK system-images 结构）。
   */
  validateSysImgDir(dir) {
    dir = String(dir || '').trim();
    if (!dir) return { ok: false, note: '目录为空' };
    try {
      if (!fs.existsSync(dir) || !fs.statSync(dir).isDirectory()) return { ok: false, note: '目录不存在' };
      const systemImg = path.join(dir, 'system.img');
      const size = fileSize(systemImg);
      const kernelOk = fs.existsSync(path.join(dir, 'kernel-ranchu')) || fs.existsSync(path.join(dir, 'kernel'));
      if (size <= MIN_SIZE.sysimg || !kernelOk) {
        return { ok: false, size, note: '目录里需要同时有 system.img 和 kernel-ranchu' };
      }
      const m = /system-images[\\/]android-(\d+)[\\/]([^\\/]+)[\\/]([^\\/]+)/.exec(dir.replace(/\//g, '\\'));
      return {
        ok: true, dir, size, compressed: false, custom: true,
        api: m ? Number(m[1]) : DEFAULT_SYSIMG.api,
        tag: m ? m[2] : DEFAULT_SYSIMG.tag,
        abi: m ? m[3] : DEFAULT_SYSIMG.abi,
      };
    } catch (e) { return { ok: false, note: e.message }; }
  }

  /**
   * 用户自定义系统镜像目录（设置 → 运行时 → 自定义系统镜像）。
   * 返回 null 表示未配置；返回对象含 ok 标记（ok:false 表示配置了但无效）。
   */
  customImageInfo() {
    let dir = '';
    try { dir = String((store.getSettings().runtime || {}).customSysImgDir || '').trim(); } catch (_) { return null; }
    if (!dir) return null;
    return this.validateSysImgDir(dir);
  }

  systemImageInfo() {
    // 自定义镜像优先：配置了就绝不再联网下载内置镜像。
    const custom = this.customImageInfo();
    if (custom && custom.ok) return custom;
    const p = this.paths();
    const roots = [p.sysImgRoot, path.join(this.root, 'system-images'), path.join(this.appRoot, 'engine', 'system-images')];
    // 先在默认位置（API34 Play）找，再退到「随便哪套镜像」。
    // 单文件发行版可能只带一套更小的 AOSP 镜像，写死 API34 会导致
    // 镜像明明在包里却报"未下载"，用户被迫联网下载一套新的。
    // Google 环境开关：关掉就优先找纯净 AOSP 镜像（android-34/google_apis），
    // 开着就优先找 Play 镜像；都没找到时下面的通用扫描会退到「随便哪套镜像」。
    const active = this.googleEnvEnabled() ? DEFAULT_SYSIMG : AOSP_SYSIMG;
    const preferred = [path.join(p.sysImgRoot, `android-${active.api}`, active.tag, active.abi),
      path.join(this.appRoot, 'engine', 'system-images',
        `android-${active.api}`, active.tag, active.abi)];
    const candidates = [...preferred];
    for (const root of roots) {
      let apis = [];
      try { apis = fs.readdirSync(root).filter((d) => /^android-\d+$/.test(d)); } catch (_) { continue; }
      apis.sort((a, b) => Number(b.split('-')[1]) - Number(a.split('-')[1]));
      for (const api of apis) {
        let tags = [];
        try { tags = fs.readdirSync(path.join(root, api)); } catch (_) { continue; }
        for (const tag of tags) {
          let abis = [];
          try { abis = fs.readdirSync(path.join(root, api, tag)); } catch (_) { continue; }
          for (const abi of abis) candidates.push(path.join(root, api, tag, abi));
        }
      }
    }
    let missing = null;
    let packed = null;   // 只找到压缩包：还算「有」，但要展开
    for (const dir of candidates) {
      const kernel = path.join(dir, 'kernel-ranchu');
      const m = /system-images[\\/]android-(\d+)[\\/]([^\\/]+)[\\/]([^\\/]+)$/.exec(dir);
      const api = m ? Number(m[1]) : DEFAULT_SYSIMG.api;
      const tag = m ? m[2] : DEFAULT_SYSIMG.tag;
      const abi = m ? m[3] : DEFAULT_SYSIMG.abi;
      // 已展开的优先
      const size = fileSize(path.join(dir, 'system.img'));
      if (size > MIN_SIZE.sysimg && fs.existsSync(kernel)) {
        return { ok: true, dir, size, api, tag, abi, compressed: false };
      }
      // 再认压缩包（包内镜像的常态）
      if (fs.existsSync(kernel)) {
        for (const name of ['system.img.xz', 'system.img.gz']) {
          const cs = fileSize(path.join(dir, name));
          if (cs > MIN_SIZE.sysimg) {
            if (!packed) packed = { ok: true, dir, size: cs, api, tag, abi, compressed: true, file: name };
            break;
          }
        }
      }
      if (!missing && fs.existsSync(dir)) {
        missing = { ok: false, dir, size, api, tag, abi, note: size ? '镜像不完整' : '缺少 system.img' };
      }
    }
    // 有压缩包就用它：需要展开，但**不缺镜像**，绝对不该触发联网下载
    if (packed) return packed;
    if (missing) return missing;
    return { ok: false, dir: p.sysImgDir, size: 0, api: DEFAULT_SYSIMG.api, tag: DEFAULT_SYSIMG.tag, note: '未下载' };
  }

  /**
   * 硬件加速状态。
   * emulator 在 Windows 上支持两种加速：WHPX（系统功能，需重启）与 AEHD（Google 自家驱动，装完即用）。
   */
  async emulatorAccel() {
    // 状态轮询每几秒一次，而 -accel-check 要拉起一个 emulator 进程，必须缓存
    if (this._cache.accel && this._cache.accelAt && Date.now() - this._cache.accelAt < 30000) {
      return this._cache.accel;
    }
    const p = this.paths();
    const exe = fs.existsSync(p.emulatorExe) ? p.emulatorExe
      : path.join(this.appRoot, 'engine', 'emulator', 'emulator.exe');
    if (!fs.existsSync(exe)) return { ok: false, kind: 'none', note: '未安装 emulator' };

    // 落盘缓存：冷启动时不再为这一项拉起 emulator 进程。
    // 「不可用」结论只信 10 分钟 —— 用户可能刚去开了虚拟化/装了 AEHD，要能立刻反映。
    const cached = this.envCacheGet(exe);
    if (cached && cached.accel) {
      const ttl = cached.accel.ok ? ENV_CACHE_TTL : ENV_CACHE_NEG_TTL;
      if (Date.now() - (cached.accelAt || 0) < ttl) {
        this._cache.accel = cached.accel;
        this._cache.accelAt = Date.now();
        return cached.accel;
      }
    }

    const aehdSys = path.join(process.env.SystemRoot || 'C:\\Windows', 'System32', 'drivers', 'aehd.sys');
    const hasAehdFile = fs.existsSync(aehdSys) || fs.existsSync(path.join(p.aehdDir, 'aehd.sys'));
    const hv = await this.hypervisor();

    const r = await run(exe, ['-accel-check'], { timeout: 30000 });
    const text = `${r.stdout}${r.stderr}`;
    const usable = /accel:\s*\n?0\b/.test(text) && !/ERROR_ACCESS_DENIED|not installed/i.test(text);

    let result;
    if (usable) {
      const kind = hasAehdFile && /aehd/i.test(text) ? 'aehd' : 'whpx';
      result = { ok: true, kind, note: t(kind === 'whpx' ? 'provision.accel.whpx' : 'provision.accel.aehd') };
    } else if (/can't find the emulator-check|corrupted tools installation/i.test(text) && hasAehdFile) {
      // 部分精简运行时包会漏掉 emulator-check.exe，导致 -accel-check 无法给出结论。
      // 此时只要 AEHD 驱动已安装，就按「可用」处理：启动时 emulator 自己会挂载驱动，
      // 避免被误判成无加速而强行 -accel off（软件模拟在部分机器上会直接崩溃）。
      result = { ok: true, kind: 'aehd', note: t('provision.accel.aehdNoCheck') };
    } else if (hasAehdFile && /aehd/i.test(text) && !/ERROR_ACCESS_DENIED/i.test(text)) {
      result = { ok: true, kind: 'aehd', note: t('provision.accel.aehd') };
    } else if (hv.dll && /whpx/i.test(text) && !/error|denied/i.test(text)) {
      result = { ok: true, kind: 'whpx', note: t('provision.accel.whpx') };
    } else {
      result = {
        ok: false,
        kind: 'none',
        whpx: hv.whpx,
        aehdInstalled: hasAehdFile,
        viaTcg: true,
        note: '未启用硬件加速：将回退软件模拟（能跑但很慢）。建议安装 AEHD 驱动或开启「虚拟机平台」',
      };
    }
    this._cache.accel = result;
    this._cache.accelAt = Date.now();
    this.envCacheSet(exe, { accel: result, accelAt: Date.now() });
    return result;
  }

  /** 下载并安装 emulator（zip 顶层就是 emulator/，直接解到 SDK root） */
  async installEmulator(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('emulator', p.root);
    const url = await this.resolveEmulatorUrl();
    const zip = path.join(p.tmp, 'emulator.zip');
    onProgress({ stage: 'download', message: '下载运行时引擎（约 440MB，走 Google 官方源）…', percent: 1 });

    await downloadAnyParallel(this._downloadUrls(url), zip, {
      connections: 8,
      minChunk: 4 * 1024 * 1024,
      onProgress: (pr) => onProgress({
        stage: 'download',
        message: `下载运行时引擎 ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`
          + (pr.speed ? `（${(pr.speed / 1048576).toFixed(1)} MB/s）` : ''),
        percent: Math.round(pr.percent * 0.85),
        canResume: true,
      }),
    });
    assertComplete(zip, MIN_SIZE.emulator, '运行时引擎');

    onProgress({ stage: 'extract', message: '解压运行时引擎…', percent: 88 });
    await this.extractZip(zip, p.root);
    fs.rmSync(zip, { force: true });

    // SDK root 必须同时具备 platform-tools，否则 emulator 拒绝启动
    this.ensurePlatformTools();

    // v0.6.12：和 adb 一样，解压前探过一次的「跑不起来」结论有 30 秒缓存，
    // 不清掉这次探查直接返回旧失败。先清缓存，再真跑一次，失败要说清原因。
    this._cache.emulatorVersion = null;
    this._cache.emulatorVerAt = 0;
    this.invalidateEnvCache();
    const v = await this.emulatorVersion();
    if (!v.ok) {
      const exe = this.paths().emulatorExe;
      const probe = await probeExecutable(exe, ['-version'], { timeout: 20000 });
      throw new Error(`运行时引擎解压后无法运行：${probe.detail || '未知原因'}。`);
    }
    this._cache.emulatorVersion = v.version;
    onProgress({ stage: 'done', message: `运行时引擎 ${v.version} 就绪`, percent: 100 });
    return v;
  }

  /** emulator 要求 SDK root 下有 platform-tools 目录，否则直接 FATAL */
  ensurePlatformTools() {
    const p = this.paths();
    fs.mkdirSync(p.adbDir, { recursive: true });
    if (fs.existsSync(p.adbExe)) return true;
    const src = [
      path.join(this.appRoot, 'engine', 'platform-tools'),
      path.join(this.appRoot, 'tools', 'platform-tools'),
      path.dirname(this.adbVersionPath() || ''),
    ].find((d) => d && fs.existsSync(path.join(d, 'adb.exe')));
    if (!src) return false;
    for (const f of ['adb.exe', 'AdbWinApi.dll', 'AdbWinUsbApi.dll']) {
      const from = path.join(src, f);
      if (fs.existsSync(from)) fs.copyFileSync(from, path.join(p.adbDir, f));
    }
    return fs.existsSync(p.adbExe);
  }

  adbVersionPath() {
    try {
      const s = store.getSettings();
      if (s.adbPath && fs.existsSync(s.adbPath)) return s.adbPath;
    } catch (_) { /* ignore */ }
    return '';
  }

  /** 只下载一份通用基础镜像（Android 14 Play x86_64），不再有「普通/兼容」两套 */
  async installSystemImage(onProgress = () => {}) {
    // 按 Google 环境开关装对应的镜像；另一份已经下载的会留着，随时能切回来
    if (this.googleEnvEnabled()) {
      if (this.playImageInfo().ok) return this.playImageInfo();
      return this.installPlayImage(onProgress);
    }
    if (this.aospImageInfo().ok) return this.aospImageInfo();
    return this.installAospImage(onProgress);
  }

  /** ARM 兼容镜像（Google Play 版）是否已就位 */
  playImageInfo() {
    // 自定义镜像优先于内置 Play 镜像：否则 imageChoice() 会因 play.ok 为真
    // 而选中内置兼容镜像，忽略用户指定的镜像。
    const custom = this.customImageInfo();
    if (custom && custom.ok) return custom;
    const p = this.paths();
    const rel = `android-${PLAY_SYSIMG.api}/${PLAY_SYSIMG.tag}/${PLAY_SYSIMG.abi}`;
    // 两个位置都看：展开目标（可写的数据目录）与包内原始位置。
    // 商店/完整版安装包里带的是 system.img.xz，第一次开机才展开 —— 这里必须
    // 认它，否则 installSystemImage / autoDeploy 会去网上重下一套。
    const dirs = [path.join(p.sysImgRoot, rel), path.join(this.root, 'system-images', rel)];
    let packed = null;
    for (const dir of dirs) {
      if (!fs.existsSync(path.join(dir, 'kernel-ranchu'))) continue;
      const size = fileSize(path.join(dir, 'system.img'));
      if (size > MIN_SIZE.sysimg) {
        return { ok: true, dir, size, api: PLAY_SYSIMG.api, tag: PLAY_SYSIMG.tag, compressed: false };
      }
      if (!packed) {
        for (const name of ['system.img.xz', 'system.img.gz']) {
          const cs = fileSize(path.join(dir, name));
          if (cs > MIN_SIZE.sysimg) {
            packed = { ok: true, dir, size: cs, api: PLAY_SYSIMG.api, tag: PLAY_SYSIMG.tag, compressed: true, file: name };
            break;
          }
        }
      }
    }
    if (packed) return packed;
    const size = fileSize(path.join(dirs[0], 'system.img'));
    return { ok: false, dir: dirs[0], size, note: size ? '镜像不完整' : '未下载' };
  }

  /** 解析 Google Play 版镜像地址（<url> 相对索引文件所在目录） */
  async resolvePlayUrl() {
    if (this._cache.playUrl) return this._cache.playUrl;
    try {
      const xml = await this._fetchText(SOURCES.playImgIndex);
      const want = `system-images;android-${PLAY_SYSIMG.api};${PLAY_SYSIMG.tag};${PLAY_SYSIMG.abi}`;
      const block = new RegExp(`<remotePackage path="${want}"[\\s\\S]*?</remotePackage>`).exec(xml);
      if (block) {
        const base = baseOf(SOURCES.playImgIndex);
        const urls = [...block[0].matchAll(/<url>([^<]+)<\/url>/g)].map((m) => absUrl(m[1], base))
          .filter((u) => /x86_64.*\.zip$/i.test(u));
        if (urls.length) {
          this._cache.playUrl = urls[urls.length - 1];
          return this._cache.playUrl;
        }
      }
    } catch (_) { /* 落兜底 */ }
    this._cache.playUrl = SOURCES.playImgFallback;
    return this._cache.playUrl;
  }

  /** 下载并安装 ARM 兼容镜像（Google Play 版，约 1.5GB） */
  async installPlayImage(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('playimg', p.sysImgRoot);
    const url = await this.resolvePlayUrl();
    const zip = path.join(p.tmp, 'play-sysimg.zip');
    onProgress({ stage: 'download', message: '下载 ARM 兼容镜像（Android 14，约 1.5GB）…', percent: 1 });
    await downloadAnyParallel(this._downloadUrls(url), zip, {
      connections: 8,
      minChunk: 4 * 1024 * 1024,
      onProgress: (pr) => onProgress({
        stage: 'download',
        message: `下载兼容镜像 ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`
          + (pr.speed ? `（${(pr.speed / 1048576).toFixed(1)} MB/s）` : ''),
        percent: Math.round(pr.percent * 0.8),
        canResume: true,
      }),
    });
    assertComplete(zip, MIN_SIZE.sysimg, '兼容镜像');

    const dest = path.join(p.sysImgRoot, `android-${PLAY_SYSIMG.api}`, PLAY_SYSIMG.tag);
    fs.mkdirSync(dest, { recursive: true });
    onProgress({ stage: 'extract', message: '解压兼容镜像（3GB，需十余秒）…', percent: 82 });
    await this.extractZip(zip, dest, {
      onEntry: (_n, i, total) => onProgress({
        stage: 'extract',
        message: `解压兼容镜像 ${i}/${total}`,
        percent: 82 + Math.round((i / Math.max(1, total)) * 15),
      }),
    });
    fs.rmSync(zip, { force: true });

    const info = this.playImageInfo();
    if (!info.ok) throw new Error('兼容镜像解压后校验失败');
    // 旧版（API 30）兼容镜像不再使用，成功装好后清理腾空间
    for (const old of ['android-30']) {
      const legacy = path.join(p.sysImgRoot, old, 'google_apis_playstore');
      if (fs.existsSync(legacy)) fs.rmSync(legacy, { recursive: true, force: true });
    }
    onProgress({ stage: 'done', message: 'ARM 兼容镜像就绪，重新启动运行时即可生效', percent: 100 });
    return info;
  }

  /** 纯净 AOSP 镜像（无 Google 服务）是否已就位 */
  aospImageInfo() {
    const custom = this.customImageInfo();
    if (custom && custom.ok) return custom;
    const p = this.paths();
    const rel = `android-${AOSP_SYSIMG.api}/${AOSP_SYSIMG.tag}/${AOSP_SYSIMG.abi}`;
    const dirs = [path.join(p.sysImgRoot, rel), path.join(this.root, 'system-images', rel)];
    let packed = null;
    for (const dir of dirs) {
      if (!fs.existsSync(path.join(dir, 'kernel-ranchu'))) continue;
      const size = fileSize(path.join(dir, 'system.img'));
      if (size > MIN_SIZE.sysimg) {
        return { ok: true, dir, size, api: AOSP_SYSIMG.api, tag: AOSP_SYSIMG.tag, compressed: false };
      }
      if (!packed) {
        for (const name of ['system.img.xz', 'system.img.gz']) {
          const cs = fileSize(path.join(dir, name));
          if (cs > MIN_SIZE.sysimg) {
            packed = { ok: true, dir, size: cs, api: AOSP_SYSIMG.api, tag: AOSP_SYSIMG.tag, compressed: true, file: name };
            break;
          }
        }
      }
    }
    if (packed) return packed;
    const size = fileSize(path.join(dirs[0], 'system.img'));
    return { ok: false, dir: dirs[0], size, api: AOSP_SYSIMG.api, tag: AOSP_SYSIMG.tag, note: size ? '镜像不完整' : '未下载' };
  }

  /** 从 google_apis 索引里解析纯净 AOSP 镜像地址（不写死版本号） */
  async resolveAospUrl() {
    if (this._cache.aospUrl) return this._cache.aospUrl;
    try {
      const xml = await this._fetchText(SOURCES.sysImgIndexes[1]);
      const want = `system-images;android-${AOSP_SYSIMG.api};${AOSP_SYSIMG.tag};${AOSP_SYSIMG.abi}`;
      const block = new RegExp(`<remotePackage path="${want}"[\\s\\S]*?</remotePackage>`).exec(xml);
      if (block) {
        const base = baseOf(SOURCES.sysImgIndexes[1]);
        const urls = [...block[0].matchAll(/<url>([^<]+)<\/url>/g)].map((m) => absUrl(m[1], base))
          .filter((u) => /x86_64.*\.zip$/i.test(u));
        if (urls.length) {
          this._cache.aospUrl = urls[urls.length - 1];
          return this._cache.aospUrl;
        }
      }
    } catch (_) { /* 落到下面的报错，不编一个假地址 */ }
    // 没有已知的兜底地址：AOSP 镜像的 revision 没人写死过，编一个很可能 404，
    // 不如直接报错让用户重试（也可能是 Google 索引暂时打不开）。
    throw new Error('下载纯净镜像失败：连不上 Google 的镜像索引，请检查网络后重试；也可以先开着 Google 环境用 Play 镜像，等有网了再切回来。');
  }

  /** 下载并安装纯净 AOSP 镜像（Android 14，约 1.5GB，无 Google 服务） */
  async installAospImage(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('aospimg', p.sysImgRoot);
    const url = await this.resolveAospUrl();
    const zip = path.join(p.tmp, 'aosp-sysimg.zip');
    onProgress({ stage: 'download', message: '下载纯净 AOSP 镜像（Android 14，约 1.5GB）…', percent: 1 });
    await downloadAnyParallel(this._downloadUrls(url), zip, {
      connections: 8,
      minChunk: 4 * 1024 * 1024,
      onProgress: (pr) => onProgress({
        stage: 'download',
        message: `下载纯净镜像 ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`
          + (pr.speed ? `（${(pr.speed / 1048576).toFixed(1)} MB/s）` : ''),
        percent: Math.round(pr.percent * 0.8),
        canResume: true,
      }),
    });
    assertComplete(zip, MIN_SIZE.sysimg, '纯净镜像');
    const dest = path.join(p.sysImgRoot, `android-${AOSP_SYSIMG.api}`, AOSP_SYSIMG.tag);
    fs.mkdirSync(dest, { recursive: true });
    onProgress({ stage: 'extract', message: '解压纯净镜像（3GB，需十余秒）…', percent: 82 });
    await this.extractZip(zip, dest, {
      onEntry: (_n, i, total) => onProgress({
        stage: 'extract',
        message: `解压纯净镜像 ${i}/${total}`,
        percent: 82 + Math.round((i / Math.max(1, total)) * 15),
      }),
    });
    fs.rmSync(zip, { force: true });
    const info = this.aospImageInfo();
    if (!info.ok) throw new Error('纯净镜像解压后校验失败');
    onProgress({ stage: 'done', message: '纯净 AOSP 镜像就绪，重新启动运行时即可生效', percent: 100 });
    return info;
  }

  /** 下载 AEHD 驱动（小文件）；安装需要管理员权限，交给引导流程 */
  async installAehd(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('aehd', p.aehdDir);
    const zip = path.join(p.tmp, 'aehd.zip');
    onProgress({ stage: 'download', message: '下载 AEHD 驱动…', percent: 10 });
    await downloadAnyParallel(this._downloadUrls(SOURCES.aehdFallback), zip, { connections: 2 });
    fs.mkdirSync(p.aehdDir, { recursive: true });
    await this.extractZip(zip, p.aehdDir);
    fs.rmSync(zip, { force: true });
    const has = fs.existsSync(path.join(p.aehdDir, 'aehd.Sys')) || fs.existsSync(path.join(p.aehdDir, 'aehd.sys'));
    if (!has) throw new Error('AEHD 驱动包解压异常');
    this._cache.accel = null;
    this._cache.accelAt = 0;
    onProgress({ stage: 'done', message: 'AEHD 驱动已就绪，需管理员权限安装', percent: 100 });
    return { ok: true, dir: p.aehdDir, installer: path.join(p.aehdDir, 'silent_install.bat') };
  }

  // ---------------- QEMU ----------------

  /** 抓取官方目录里最新的安装包文件名（不写死版本号） */
  async resolveQemuUrl() {
    const configured = store.getSettings().runtime.qemuUrl;
    if (configured && configured.trim()) return configured.trim();
    try {
      const { openStream } = require('./download');
      const res = await openStream(SOURCES.qemuIndex);
      const html = await new Promise((resolve, reject) => {
        let d = '';
        res.on('data', (c) => { d += c; if (d.length > 512 * 1024) res.destroy(); });
        res.on('end', () => resolve(d));
        res.on('error', reject);
      });
      const files = [...html.matchAll(/href="([^"]*qemu-w64-setup-(\d+)\.exe)"/g)]
        .map((m) => ({ file: m[1], ver: Number(m[2]) }))
        .sort((a, b) => b.ver - a.ver);
      if (files.length) {
        const f = files[0].file.replace(/^.*\//, '');
        return new URL(f, SOURCES.qemuIndex).href;
      }
    } catch (_) { /* 落到备用源 */ }
    return SOURCES.qemuFallback[0];
  }

  async installQemu(onProgress = () => {}) {
    const p = this.ensureDirs();
    await this.guardDisk('qemu', p.root);
    const setup = path.join(p.tmp, 'qemu-setup.exe');

    onProgress({ stage: 'resolve', message: '查找最新 QEMU 版本…', percent: 1 });
    const url = await this.resolveQemuUrl();
    onProgress({ stage: 'download', message: `下载 QEMU（约 200MB）…`, percent: 2, url });

    await download(url, setup, {
      resume: true,
      onProgress: (pr) => onProgress({
        stage: 'download',
        message: `下载 QEMU… ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`
          + (pr.speed ? `（${(pr.speed / 1024).toFixed(0)} KB/s）` : ''),
        percent: pr.percent,
        canResume: true,
      }),
    });
    assertComplete(setup, MIN_SIZE.qemu, 'QEMU 安装包');

    onProgress({ stage: 'install', message: '正在安装 QEMU（静默）…', percent: 96 });
    // qemu-w64-setup 是 NSIS 安装器：/S 静默，/D 指定目录（必须最后且不加引号）
    const target = p.qemuDir;
    fs.mkdirSync(target, { recursive: true });
    await new Promise((resolve) => {
      const proc = spawn(setup, ['/S', `/D=${target}`], { windowsHide: true, stdio: 'ignore' });
      proc.on('exit', () => resolve());
      proc.on('error', () => resolve());
      setTimeout(() => { try { proc.kill(); } catch (_) {} resolve(); }, 600000);
    });

    const v = await this.qemuVersion();
    if (!v.ok) {
      throw new Error('QEMU 安装后未找到 qemu-system-x86_64.exe：可手动下载 QEMU 并解压到 engine/qemu/');
    }
    fs.rmSync(setup, { force: true });
    this._cache.qemuVersion = v.version;
    onProgress({ stage: 'done', message: `QEMU ${v.version} 就绪`, percent: 100 });
    return v;
  }

  // ---------------- 系统镜像 ----------------

  async downloadIso(onProgress = () => {}) {
    const p = this.ensureDirs();
    const s = store.getSettings();
    const dest = s.runtime.isoPath || p.iso;
    await this.guardDisk('iso', path.dirname(dest));
    const custom = s.runtime.isoUrl && s.runtime.isoUrl.trim();
    const urls = custom ? [custom, ...SOURCES.iso] : SOURCES.iso;

    onProgress({ stage: 'download', message: '下载 Android-x86 9.0-r2（约 900MB，8 线程分块）…', percent: 1 });
    const r = await downloadAnyParallel(urls, dest, {
      connections: 8,
      onProgress: (pr) => onProgress({
        stage: 'download',
        message: `下载系统镜像… ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`
          + (pr.speed ? `（${(pr.speed / 1024).toFixed(0)} KB/s）` : ''),
        percent: pr.percent,
        canResume: true,
      }),
    });

    const info = this.inspectIso(dest);
    if (!info.ok) {
      throw new Error(`系统镜像不可用：${info.reason}${info.size && info.size < MIN_SIZE.iso ? '，可再次点击继续断点续传' : ''}`);
    }

    store.saveSettings({ runtime: { isoPath: dest } });
    onProgress({ stage: 'done', message: `系统镜像就绪（${(info.size / 1073741824).toFixed(2)} GB）`, percent: 100, path: dest });
    return { ...r, ...info };
  }

  /** 校验用户导入的镜像/ISO */
  inspectImage(file) {
    const size = fileSize(file);
    if (!size) throw new Error('文件不存在或为空');
    const fd = fs.openSync(file, 'r');
    const head4 = Buffer.alloc(4);
    fs.readSync(fd, head4, 0, 4, 0);
    fs.closeSync(fd);
    const magic = head4.toString('hex');
    let kind = 'unknown';
    if (magic === '514649fb') kind = 'qcow2';
    else if (head4.toString('ascii', 0, 4) === 'KDMV') kind = 'vmdk';
    else if (size > 400 * 1024 * 1024 && magic !== '00000000') kind = 'raw-or-iso';
    return { kind, size, path: file };
  }

  importIso(file) {
    const info = this.inspectIso(file);
    if (!info.ok) {
      const e = new Error(info.reason || '镜像文件不可用');
      e.invalidIso = true;
      throw e;
    }
    store.saveSettings({ runtime: { isoPath: file } });
    return { ok: true, ...info };
  }

  importDisk(file) {
    const info = this.inspectImage(file);
    store.saveSettings({ runtime: { diskPath: file } });
    return { ok: true, ...info };
  }

  // ---------------- 虚拟磁盘 ----------------

  async createDisk(sizeGB = 24, onProgress = () => {}) {
    const p = this.ensureDirs();
    const s = store.getSettings();
    const dest = s.runtime.diskPath || p.disk;
    if (fileSize(dest) > MIN_SIZE.disk) return { ok: true, path: dest, existed: true };

    onProgress({ stage: 'disk', message: `创建 ${sizeGB}GB 虚拟磁盘…`, percent: 40 });
    const qemuImg = fs.existsSync(p.qemuImg)
      ? p.qemuImg
      : path.join(path.dirname(store.getSettings().runtime.qemuPath || ''), 'qemu-img.exe');

    const tool = fs.existsSync(qemuImg) ? qemuImg : null;
    if (tool) {
      const r = await run(tool, ['create', '-f', 'qcow2', dest, `${sizeGB}G`], { timeout: 120000 });
      if (!r.ok) throw new Error(`qemu-img 创建虚拟磁盘失败：${r.stderr || r.stdout}`);
    } else {
      throw new Error('未找到 qemu-img.exe，请先安装 QEMU');
    }
    store.saveSettings({ runtime: { diskPath: dest } });
    onProgress({ stage: 'done', message: '虚拟磁盘已创建', percent: 100, path: dest });
    return { ok: true, path: dest, size: fileSize(dest) };
  }

  // ---------------- 系统镜像可达性预检 ----------------

  async probeSources() {
    const [adb, qemu, iso] = await Promise.all([
      head(SOURCES.adb[0]),
      head(SOURCES.qemuFallback[0]),
      head(SOURCES.iso[0]),
    ]);
    return { adb, qemu, iso };
  }
}

module.exports = { Provisioner, SOURCES, MIN_SIZE, absUrl, baseOf, isLockError, probeExecutable };
