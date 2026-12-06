'use strict';
/**
 * WinDroid: Magisk one-click.
 *
 * WinDroid's magisk.js only accepts a user-supplied patched ramdisk
 * (`-ramdisk <file>`) and never patches anything itself. WinDroid
 * automates the step the user currently has to do by hand:
 *
 *   1. Take the stock ramdisk.img from the selected system image.
 *   2. Ask the Magisk app (installed as a normal APK in the emulator)
 *      to patch it, producing ramdisk-magisk.img.
 *   3. Launch the emulator with `-ramdisk ramdisk-magisk.img`.
 *   4. If patching fails, boot normally without root - never brick
 *      the boot. Root is a reversible toggle in settings.
 *
 * This file is the plan + the safe launch-args helper. The actual
 * patching step runs inside the emulator via adb + the Magisk app,
 * so no Magisk binary is downloaded or bundled by WinDroid - the
 * user installs the official Magisk APK, same as on a real phone.
 * The helper below only decides which ramdisk to pass to the emulator.
 */

const fs = require('fs');
const path = require('path');
const { sniffRamdisk } = require('./magisk');

function patchedRamdiskPath(runtimeDir) {
  return path.join(runtimeDir, 'ramdisk-magisk.img');
}

function stockRamdiskPath(runtimeDir) {
  return path.join(runtimeDir, 'ramdisk.img');
}

/**
 * @param {{enabled:boolean, runtimeDir:string}} opts
 * @returns {string[]} emulator launch args, [] when root is off or no patched ramdisk exists
 */
function launchArgs({ enabled, runtimeDir }) {
  if (!enabled || !runtimeDir) return [];
  const patched = patchedRamdiskPath(runtimeDir);
  try {
    if (!fs.statSync(patched).isFile()) return [];
  } catch (_) {
    return [];
  }
  return ['-ramdisk', patched];
}


const MAGISK_PKG = 'com.topjohnwu.magisk';
// 官方 Magisk 发布页（只用来告诉用户去哪下载，WinDroid 自己绝不下载 Magisk）
const MAGISK_RELEASES = 'https://github.com/topjohnwu/Magisk/releases';
const PATCH_WAIT_MS = 10 * 60 * 1000; // 在 Magisk 里点修补最多等 10 分钟

function _err(code, message) {
  const e = new Error(message);
  e.code = code;
  return e;
}

/**
 * 真正的一键修补：把原版 ramdisk.img 传进模拟器，让 Magisk App 打补丁，再取回来。
 *
 * 流程（全程在模拟器里，不动用户电脑上的任何文件，除了最后存 ramdisk-magisk.img）：
 *   1. 确认模拟器已开机（没开机就直接报错，不会傻等）。
 *   2. 找到当前系统镜像里的原版 ramdisk.img。
 *   3. 检查模拟器里有没有 Magisk App；没有的话，如果用户给了 APK 就先装上，
 *      没给就报错并告诉他去哪下载（code = NO_MAGISK_APP）。
 *   4. 把原版 ramdisk 推到 /sdcard/Download/ramdisk.img，并打开 Magisk App。
 *   5. 等用户在 Magisk 里点一下：「安装」→「选择并修补一个文件」→ 选 ramdisk.img →「开始」。
 *      这一步没法全自动 —— Magisk 故意要人在 App 里点确认，任何绕过它的办法
 *      都会在新版 Magisk 上失效，而且也不安全。
 *   6. 轮询 /sdcard/Download/magisk_patched-*.img，出现后拉回 runtimeDir，
 *      校验通过才算成功；下次启动模拟器就会用它开机，root 开关正式生效。
 *
 * @param {{client:{shell:Function,push:Function,pull:Function,install:Function,isOnline:Function},
 *   imageDir:string, runtimeDir:string, apkPath?:string,
 *   onProgress?:(p:{stage:string,message:string,percent?:number})=>void,
 *   pollMs?:number, timeoutMs?:number}} opts
 */
async function autoPatch({
  client, imageDir, runtimeDir, apkPath,
  onProgress = () => {}, pollMs = 5000, timeoutMs = PATCH_WAIT_MS,
}) {
  const log = (stage, message, percent) => onProgress({ stage, message, percent });

  // 1. 模拟器必须先开机
  let online = false;
  try { online = await client.isOnline(); } catch (_) { /* 当没开机处理 */ }
  if (!online) {
    throw _err('NOT_ONLINE', '模拟器还没开机：先点「启动运行时」，等安卓桌面出现再点这个按钮。');
  }

  // 2. 原版 ramdisk：当前镜像目录优先，运行时目录兜底
  const candidates = [imageDir, runtimeDir].filter(Boolean)
    .map((d) => path.join(d, 'ramdisk.img'));
  const stock = candidates.find((f) => {
    try { return fs.statSync(f).isFile(); } catch (_) { return false; }
  });
  if (!stock) {
    throw _err('NO_STOCK_RAMDISK', '找不到原版 ramdisk.img：系统镜像还没装好，先完成「运行时」的一键部署。');
  }

  // 3. Magisk App 在不在
  const pm = await client.shell(`pm list packages ${MAGISK_PKG}`).catch(() => '');
  const hasApp = String(pm || '').includes(MAGISK_PKG);
  if (!hasApp) {
    if (apkPath && fs.existsSync(apkPath)) {
      log('install', '模拟器里还没装 Magisk，正在装你给的 APK…', 5);
      await client.install(apkPath);
    } else {
      throw _err('NO_MAGISK_APP',
        `模拟器里还没装 Magisk App：先去 ${MAGISK_RELEASES} 下载官方 Magisk APK，拖进 WinDroid 装上，再点这个按钮。`);
    }
  }

  // 4. 把原版 ramdisk 传进去，并打开 Magisk App
  log('push', '把原版 ramdisk 传进模拟器…', 15);
  await client.shell('mkdir -p /sdcard/Download').catch(() => {});
  await client.push(stock, '/sdcard/Download/ramdisk.img');
  log('wait-user', '已打开 Magisk：点「安装」→「选择并修补一个文件」→ 选 ramdisk.img →「开始」', 30);
  // monkey 最稳（按包名启动，不依赖 Activity 类名）；am start 是兜底
  await client.shell(`monkey -p ${MAGISK_PKG} -c android.intent.category.LAUNCHER 1`).catch(() => {});
  await client.shell(`am start -n ${MAGISK_PKG}/.ui.MainActivity`).catch(() => {});

  // 5. 轮询修补好的文件
  const started = Date.now();
  const dest = patchedRamdiskPath(runtimeDir);
  for (;;) {
    const elapsed = Math.floor((Date.now() - started) / 1000);
    if (Date.now() - started > timeoutMs) {
      throw _err('TIMEOUT',
        '等了 10 分钟还没等到修补好的文件：在 Magisk 里点「安装」→「选择并修补一个文件」→ 选 /sdcard/Download/ramdisk.img →「开始」，做完再点这个按钮。');
    }
    const mins = Math.floor(elapsed / 60);
    const secs = elapsed % 60;
    log('wait-user',
      `等你在 Magisk 里点完修补…已等 ${mins}分${secs}秒（最长等 10 分钟）`,
      30 + Math.min(60, Math.round((elapsed / (timeoutMs / 1000)) * 60)));
    const out = await client.shell('ls /sdcard/Download/magisk_patched-*.img 2>/dev/null').catch(() => '');
    const found = String(out || '').split('\n').map((x) => x.trim())
      .filter((x) => /magisk_patched-.*\.img$/i.test(x));
    if (found.length) {
      log('pull', '找到修补好的文件，正在取回…', 92);
      fs.mkdirSync(runtimeDir, { recursive: true });
      await client.pull(found[0], dest);
      const kind = sniffRamdisk(dest);
      let size = 0;
      try { size = fs.statSync(dest).size; } catch (_) { /* 校验失败处理 */ }
      if (kind === 'unknown' || size < 1024 * 1024) {
        throw _err('BAD_PATCHED', '取回的文件校验失败（不是有效的 ramdisk）：删掉模拟器里 /sdcard/Download/magisk_patched-*.img 再重新修补一次。');
      }
      log('done', '搞定！重启一次运行时（先「停止内置虚拟机」再「启动运行时」），root 就生效了。', 100);
      return { ok: true, path: dest, kind, size };
    }
    await new Promise((r) => setTimeout(r, pollMs));
  }
}

module.exports = { patchedRamdiskPath, stockRamdiskPath, launchArgs, autoPatch, MAGISK_PKG, MAGISK_RELEASES };
