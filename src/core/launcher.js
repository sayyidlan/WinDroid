'use strict';
/**
 * WinDroid: Lawnchair 桌面启动器（一键安装 + 设为默认桌面）。
 *
 * 为什么是 Lawnchair，而不是 Nova Launcher：
 *   - Nova Launcher 是闭源商业软件，不能捆绑、不能再分发，WinDroid 不碰它。
 *   - Lawnchair 是真正的开源启动器（Apache-2.0，github.com/LawnchairLauncher/lawnchair，
 *     约 14,000 stars），基于 Android 自带的 Launcher3，加了 Pixel 风格的桌面、
 *     应用抽屉、图标包支持，没有广告、没有内购。
 *
 * 怎么装（不捆绑 APK，原因写在下面）：
 *   1. 从 GitHub Releases 取最新 beta（目前是 v15.0.0-beta3.0，2026-04-18，
 *      Lawnchair.15.0.0.Beta.3.0.apk，约 17MB，包名 app.lawnchair，要求 Android 8.0+）。
 *      Lawnchair 从 2018 年后就再没有标过 stable，所有 beta 都标成 prerelease，
 *      所以不能用 /releases/latest（会跳过它们），要自己扫列表、跳过 nightly。
 *   2. 下载到运行时临时目录（下过一次就缓存着，不重复下载），adb install 装进模拟器。
 *   3. 用 `cmd package set-home-activity` 把它设成默认桌面（Android 10+ 也会
 *      试 `cmd role add-role-holder`），再按一次 Home 键确认。
 *
 * 为什么不直接把 APK 打进安装包：
 *   - APK 会过期（Lawnchair 还在持续发版），打进去等于发一个迟早过时的旧版；
 *   - 17MB 白占安装包体积，每个用户第一次用才需要它；
 *   - 从官方 GitHub 下载，用户拿到的是开发者签名的原版，不用信任 WinDroid 的转手。
 *   如果 GitHub API 打不开，就用上面那个已经验证过的 beta3 直链兜底。
 */

const fs = require('fs');
const path = require('path');
const https = require('https');
const { downloadAnyParallel } = require('./download');
const { Sources } = require('./sources');

const LAWNCHAIR = {
  name: 'Lawnchair',
  pkg: 'app.lawnchair',
  license: 'Apache-2.0',
  repo: 'LawnchairLauncher/lawnchair',
  releasesApi: 'https://api.github.com/repos/LawnchairLauncher/lawnchair/releases?per_page=10',
  // 兜底直链：2026-12-06 从 GitHub API 实测验证过的最新 beta
  fallbackTag: 'v15.0.0-beta3.0',
  fallbackUrl: 'https://github.com/LawnchairLauncher/lawnchair/releases/download/v15.0.0-beta3.0/Lawnchair.15.0.0.Beta.3.0.apk',
  fallbackSize: 17314003,
};

function _err(code, message) {
  const e = new Error(message);
  e.code = code;
  return e;
}

/** 默认的 GitHub API 请求（带 User-Agent，否则 GitHub 直接 403）。 */
function defaultFetchJson(url) {
  return new Promise((resolve, reject) => {
    const req = https.get(url, {
      headers: { 'User-Agent': 'WinDroid', Accept: 'application/vnd.github+json' },
    }, (res) => {
      let data = '';
      res.on('data', (c) => { data += c; if (data.length > 4 * 1024 * 1024) req.destroy(); });
      res.on('end', () => {
        if (res.statusCode >= 200 && res.statusCode < 300) {
          try { resolve(JSON.parse(data)); } catch (e) { reject(e); }
        } else {
          reject(new Error(`GitHub API ${res.statusCode}`));
        }
      });
    });
    req.on('error', reject);
    req.setTimeout(15000, () => req.destroy(new Error('GitHub API timeout')));
  });
}

/**
 * 从 releases 列表里挑一个能用的 APK（纯函数，方便单测）。
 * 规则：跳过草稿、跳过 nightly（那是 16-dev 的 debug 包）、跳过没有正式 APK 的；
 * 其余按列表顺序（GitHub 默认按发布时间倒序），第一个就是最新 beta。
 */
function pickReleaseAsset(releases) {
  for (const r of releases || []) {
    if (!r || r.draft) continue;
    if (String(r.tag_name || '').toLowerCase() === 'nightly') continue;
    const asset = (r.assets || []).find((a) => (
      /\.apk$/i.test(a.name || '') && !/debug/i.test(a.name || '')
    ));
    if (!asset) continue;
    return {
      tag: r.tag_name,
      name: asset.name,
      url: asset.browser_download_url,
      size: asset.size || 0,
    };
  }
  return null;
}

/** 解析最新 Lawnchair APK 地址；API 失败就用验证过的 beta3 直链兜底。 */
async function resolveApkUrl(fetchJson = defaultFetchJson) {
  try {
    const releases = await fetchJson(LAWNCHAIR.releasesApi);
    const picked = pickReleaseAsset(releases);
    if (picked && picked.url) return picked;
  } catch (_) { /* 落到兜底 */ }
  return {
    tag: LAWNCHAIR.fallbackTag,
    name: 'Lawnchair.15.0.0.Beta.3.0.apk',
    url: LAWNCHAIR.fallbackUrl,
    size: LAWNCHAIR.fallbackSize,
  };
}

async function isInstalled(client) {
  const out = await client.shell(`pm list packages ${LAWNCHAIR.pkg}`).catch(() => '');
  return String(out || '').includes(LAWNCHAIR.pkg);
}

/** 当前默认桌面是哪个组件（`cmd package resolve-activity --brief …` 的首行）。 */
async function resolveHomeActivity(client) {
  const out = await client.shell(
    'cmd package resolve-activity --brief -a android.intent.action.MAIN -c android.intent.category.HOME',
  ).catch(() => '');
  const line = String(out || '').split('\n').map((x) => x.trim()).find((x) => x.includes('/'));
  return line || '';
}

/** 找出 Lawnchair 的 HOME 组件（不写死 Activity 名，装完现查最准）。 */
async function findHomeActivity(client) {
  const out = await client.shell(
    'cmd package query-activities --brief -a android.intent.action.MAIN -c android.intent.category.HOME',
  ).catch(() => '');
  const line = String(out || '').split('\n').map((x) => x.trim())
    .find((x) => x.startsWith(`${LAWNCHAIR.pkg}/`));
  return line || null;
}

/**
 * 把 Lawnchair 设成默认桌面。Android 10+ 用 RoleManager 也行，
 * 所以按顺序试几种写法，每试一次就查一次到底生效没有。
 */
async function setDefault(client) {
  const component = await findHomeActivity(client);
  const tries = [];
  if (component) tries.push(`cmd package set-home-activity --user 0 ${component}`);
  tries.push(`cmd role add-role-holder android.app.role.HOME ${LAWNCHAIR.pkg}`);
  if (component) tries.push(`cmd package set-home-activity ${component}`);
  for (const cmd of tries) {
    await client.shell(cmd).catch(() => '');
    const cur = await resolveHomeActivity(client);
    if (cur && cur.includes(LAWNCHAIR.pkg)) return { ok: true, component: component || cur };
  }
  const cur = await resolveHomeActivity(client);
  return { ok: !!(cur && cur.includes(LAWNCHAIR.pkg)), component: component || cur };
}

async function status(client) {
  const installed = await isInstalled(client);
  if (!installed) return { installed: false, isDefault: false };
  const cur = await resolveHomeActivity(client);
  return { installed: true, isDefault: cur.includes(LAWNCHAIR.pkg), currentHome: cur };
}

/**
 * 一键装 Lawnchair 并设成默认桌面。
 * @param {{client, tmpDir:string, onProgress?:Function, fetchJson?:Function, downloadFn?:Function}} opts
 */
async function install({ client, tmpDir, onProgress = () => {}, fetchJson, downloadFn }) {
  const log = (stage, message, percent) => onProgress({ stage, message, percent });
  const online = await client.isOnline().catch(() => false);
  if (!online) {
    throw _err('NOT_ONLINE', '模拟器还没开机：先点「启动运行时」，等安卓桌面出现再点这个按钮。');
  }
  const already = await isInstalled(client);
  let tag = '';
  if (!already) {
    log('download', '正在找 Lawnchair 最新版…', 5);
    const rel = await resolveApkUrl(fetchJson);
    tag = rel.tag;
    const apkPath = path.join(tmpDir, 'lawnchair.apk');
    let needDownload = true;
    try {
      if (rel.size && fs.statSync(apkPath).size === rel.size) needDownload = false;
    } catch (_) { /* 没下过就下载 */ }
    if (needDownload) {
      log('download', `正在下载 Lawnchair ${tag}（约 ${Math.round(rel.size / 1048576) || 17}MB，一次就好）…`, 10);
      const dl = downloadFn || downloadAnyParallel;
      // v0.6.13: GitHub 直链也挂 ghfast / gh-proxy 候选（国内直连 github.com
      // 经常几十 KB/s 或超时）；原地址排第一，镜像由下载器探针自动筛选。
      const urls = new Sources(() => { try { return require('./store').getSettings(); } catch (_) { return {}; } }).candidates(rel.url);
      await dl(urls.length ? urls : [rel.url], apkPath, {
        connections: 2,
        minChunk: 4 * 1024 * 1024,
        onProgress: (pr) => log('download',
          `下载 Lawnchair ${(pr.got / 1048576).toFixed(0)}MB / ${(pr.total / 1048576).toFixed(0)}MB`,
          10 + Math.round((pr.percent || 0) * 0.6)),
      });
    }
    log('install', '正在装进模拟器…', 75);
    await client.install(apkPath);
  }
  log('default', '正在把它设成默认桌面…', 85);
  const def = await setDefault(client);
  // 按一次 Home，让用户亲眼看到新桌面
  await client.shell('input keyevent KEYCODE_HOME').catch(() => {});
  log('done', def.ok
    ? '搞定！按 Home 键就是 Lawnchair 桌面了，长按桌面空白处可以换壁纸、调图标大小。'
    : '装好了，但没能自动设成默认：按 Home 键，在弹出的选择里点 Lawnchair，再点「始终」。', 100);
  return { ok: true, installed: !already, defaultSet: def.ok, tag, component: def.component || null };
}

module.exports = {
  LAWNCHAIR,
  pickReleaseAsset,
  resolveApkUrl,
  isInstalled,
  findHomeActivity,
  resolveHomeActivity,
  setDefault,
  status,
  install,
};
