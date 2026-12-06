'use strict';
/** 0.6.9 新功能单测：Lawnchair 桌面启动器（选版、设默认桌面，全部用 mock，不联网、不碰真模拟器） */

const assert = require('assert');
const fs = require('fs');
const os = require('os');
const path = require('path');

let passed = 0;
let failed = 0;
async function test(name, fn) {
  try {
    await fn();
    passed++;
    console.log(`  ✓ ${name}`);
  } catch (e) {
    failed++;
    console.error(`  ✗ ${name}\n    ${e.stack || e.message}`);
  }
}

const FAKE_RELEASES = [
  { tag_name: 'nightly', prerelease: true, draft: false, assets: [
    { name: 'Lawnchair.Debug.16-dev.Nightly-CI_1.apk', size: 17989846, browser_download_url: 'https://example.invalid/nightly.apk' },
  ] },
  { tag_name: 'v15.0.0-beta3.0', prerelease: true, draft: false, assets: [
    { name: 'Lawnchair.15.0.0.Beta.3.0.apk', size: 17314003, browser_download_url: 'https://github.com/LawnchairLauncher/lawnchair/releases/download/v15.0.0-beta3.0/Lawnchair.15.0.0.Beta.3.0.apk' },
  ] },
  { tag_name: 'v14.0.0-beta3', prerelease: true, draft: false, assets: [
    { name: 'Lawnchair.14.0.0.Beta.3.apk', size: 16574139, browser_download_url: 'https://example.invalid/14.apk' },
  ] },
];

/** mock adb client：装没装 Lawnchair、当前默认桌面都可配 */
function mockClient({ installed = false, home = 'com.android.launcher3/.Launcher' } = {}) {
  let currentHome = home;
  return {
    isOnline: async () => true,
    shell: async (cmd) => {
      if (cmd.includes('pm list packages')) return installed ? 'package:app.lawnchair' : '';
      if (cmd.includes('query-activities')) {
        return installed
          ? 'com.android.launcher3/.Launcher\napp.lawnchair/.Launcher'
          : 'com.android.launcher3/.Launcher';
      }
      if (cmd.includes('resolve-activity')) return currentHome;
      if (cmd.includes('set-home-activity')) {
        const m = /app\.lawnchair\/\S+/.exec(cmd);
        if (m) currentHome = m[0];
        return '';
      }
      if (cmd.includes('add-role-holder')) {
        if (installed) currentHome = 'app.lawnchair/.Launcher';
        return '';
      }
      return '';
    },
    install: async () => { installed = true; },
  };
}

(async () => {
  console.log('[Lawnchair 桌面启动器]');
  const launcher = require('../src/core/launcher');

  await test('选版：跳过 nightly 调试包，选最新 beta（v15 Beta 3）', () => {
    const picked = launcher.pickReleaseAsset(FAKE_RELEASES);
    assert.strictEqual(picked.tag, 'v15.0.0-beta3.0');
    assert.strictEqual(picked.name, 'Lawnchair.15.0.0.Beta.3.0.apk');
    assert.strictEqual(picked.size, 17314003);
    assert.ok(picked.url.includes('releases/download/v15.0.0-beta3.0/'));
  });

  await test('选版：全是草稿/nightly 时返回 null，不硬挑一个错的', () => {
    assert.strictEqual(launcher.pickReleaseAsset([
      { tag_name: 'nightly', draft: false, assets: [{ name: 'Lawnchair.Debug.apk' }] },
      { tag_name: 'v99', draft: true, assets: [{ name: 'Lawnchair.apk' }] },
    ]), null);
  });

  await test('解析地址：GitHub API 失败时用验证过的 beta3 直链兜底，不编新地址', async () => {
    const rel = await launcher.resolveApkUrl(async () => { throw new Error('no network'); });
    assert.strictEqual(rel.tag, 'v15.0.0-beta3.0');
    assert.strictEqual(rel.url, launcher.LAWNCHAIR.fallbackUrl);
  });

  await test('解析地址：API 正常时用最新 beta，不用兜底', async () => {
    const rel = await launcher.resolveApkUrl(async () => FAKE_RELEASES);
    assert.strictEqual(rel.tag, 'v15.0.0-beta3.0');
  });

  await test('元数据：Lawnchair 是 Apache-2.0 开源，不是 Nova', () => {
    assert.strictEqual(launcher.LAWNCHAIR.license, 'Apache-2.0');
    assert.strictEqual(launcher.LAWNCHAIR.pkg, 'app.lawnchair');
    assert.strictEqual(launcher.LAWNCHAIR.repo, 'LawnchairLauncher/lawnchair');
  });

  await test('设默认桌面：从 query-activities 现查组件名，不写死 Activity', async () => {
    const client = mockClient({ installed: true });
    const component = await launcher.findHomeActivity(client);
    assert.strictEqual(component, 'app.lawnchair/.Launcher');
    const r = await launcher.setDefault(client);
    assert.strictEqual(r.ok, true);
    const cur = await launcher.resolveHomeActivity(client);
    assert.ok(cur.includes('app.lawnchair'), '默认桌面应已变成 Lawnchair');
  });

  await test('状态：没装 / 装了但不是默认 / 是默认，三种都分得清', async () => {
    assert.deepStrictEqual(await launcher.status(mockClient({ installed: false })), { installed: false, isDefault: false });
    const notDefault = await launcher.status(mockClient({ installed: true, home: 'com.android.launcher3/.Launcher' }));
    assert.strictEqual(notDefault.installed, true);
    assert.strictEqual(notDefault.isDefault, false);
    const isDefault = await launcher.status(mockClient({ installed: true, home: 'app.lawnchair/.Launcher' }));
    assert.strictEqual(isDefault.isDefault, true);
  });

  await test('一键安装：下载 → 安装 → 设默认，全程走 mock，不碰网络', async () => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'lawn-'));
    try {
      const stages = [];
      const client = mockClient({ installed: false });
      let downloaded = '';
      const r = await launcher.install({
        client, tmpDir: tmp,
        fetchJson: async () => FAKE_RELEASES,
        downloadFn: async ([url], dest) => { downloaded = url; fs.writeFileSync(dest, 'fake-apk'); },
        onProgress: (p) => stages.push(p.stage),
      });
      assert.strictEqual(r.ok, true);
      assert.strictEqual(r.installed, true, '这次是新装的');
      assert.strictEqual(r.defaultSet, true, '应设成默认桌面');
      assert.ok(downloaded.includes('v15.0.0-beta3.0'), '应从官方 GitHub 下载');
      assert.ok(stages.includes('download') && stages.includes('install') && stages.includes('done'));
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('已装过：不再重复下载，直接设默认', async () => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'lawn-'));
    try {
      const client = mockClient({ installed: true });
      let downloads = 0;
      const r = await launcher.install({
        client, tmpDir: tmp,
        fetchJson: async () => FAKE_RELEASES,
        downloadFn: async () => { downloads += 1; },
      });
      assert.strictEqual(r.ok, true);
      assert.strictEqual(r.installed, false, '已装过就不算新装');
      assert.strictEqual(downloads, 0, '不应重复下载');
      assert.strictEqual(r.defaultSet, true);
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
  if (failed) process.exit(1);
})();
