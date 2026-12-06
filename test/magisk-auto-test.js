'use strict';
/** 0.6.9 新功能单测：Magisk 一键修补 ramdisk（编排逻辑，全部用 mock client，不碰真模拟器） */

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

function makeTmp() {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mgauto-'));
  const imageDir = path.join(tmp, 'img');
  const runtimeDir = path.join(tmp, 'rt');
  fs.mkdirSync(imageDir, { recursive: true });
  fs.mkdirSync(runtimeDir, { recursive: true });
  // 原版 ramdisk：gzip 魔数 + 足够大（>1MB 校验）
  const stock = path.join(imageDir, 'ramdisk.img');
  const buf = Buffer.alloc(2 * 1024 * 1024);
  buf[0] = 0x1f; buf[1] = 0x8b;
  fs.writeFileSync(stock, buf);
  return { tmp, imageDir, runtimeDir, stock };
}

/** mock adb client：shell/push/pull/install/isOnline 全可配 */
function mockClient({ online = true, magiskApp = true, patchedAtPoll = 2 } = {}) {
  let polls = 0;
  return {
    _polls: () => polls,
    isOnline: async () => online,
    shell: async (cmd) => {
      if (cmd.includes('pm list packages')) return magiskApp ? 'package:com.topjohnwu.magisk' : '';
      if (cmd.includes('ls /sdcard/Download/magisk_patched')) {
        polls += 1;
        return polls >= patchedAtPoll ? '/sdcard/Download/magisk_patched-27000_abc.img' : '';
      }
      return '';
    },
    push: async () => {},
    pull: async (_remote, local) => {
      const buf = Buffer.alloc(2 * 1024 * 1024);
      buf[0] = 0x1f; buf[1] = 0x8b;
      fs.writeFileSync(local, buf);
    },
    install: async () => {},
  };
}

(async () => {
  console.log('[Magisk 一键修补]');
  const magiskAuto = require('../src/core/magisk-auto');

  await test('happy path：传 ramdisk → 等用户点修补 → 取回并校验', async () => {
    const { tmp, imageDir, runtimeDir } = makeTmp();
    try {
      const stages = [];
      const r = await magiskAuto.autoPatch({
        client: mockClient({ patchedAtPoll: 2 }),
        imageDir, runtimeDir,
        onProgress: (p) => stages.push(p.stage),
        pollMs: 5,
      });
      assert.strictEqual(r.ok, true);
      assert.ok(fs.existsSync(path.join(runtimeDir, 'ramdisk-magisk.img')), '应生成 ramdisk-magisk.img');
      assert.ok(stages.includes('push') && stages.includes('wait-user') && stages.includes('done'), '应经过 push/wait-user/done');
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('模拟器没开机：直接报错 NOT_ONLINE，不傻等', async () => {
    const { tmp, imageDir, runtimeDir } = makeTmp();
    try {
      await assert.rejects(
        magiskAuto.autoPatch({ client: mockClient({ online: false }), imageDir, runtimeDir, pollMs: 5 }),
        (e) => e.code === 'NOT_ONLINE',
      );
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('没有 Magisk App 且没给 APK：报错 NO_MAGISK_APP，并告诉去哪下载', async () => {
    const { tmp, imageDir, runtimeDir } = makeTmp();
    try {
      await assert.rejects(
        magiskAuto.autoPatch({ client: mockClient({ magiskApp: false }), imageDir, runtimeDir, pollMs: 5 }),
        (e) => e.code === 'NO_MAGISK_APP' && /topjohnwu\/Magisk/.test(e.message),
      );
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('没有 Magisk App 但给了 APK：先装 APK 再继续', async () => {
    const { tmp, imageDir, runtimeDir } = makeTmp();
    try {
      const apk = path.join(tmp, 'magisk.apk');
      fs.writeFileSync(apk, 'fake-apk');
      let installed = false;
      const client = mockClient({ magiskApp: false, patchedAtPoll: 1 });
      client.install = async () => { installed = true; };
      const r = await magiskAuto.autoPatch({ client, imageDir, runtimeDir, apkPath: apk, pollMs: 5 });
      assert.strictEqual(r.ok, true);
      assert.strictEqual(installed, true, '应先安装给定的 APK');
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('找不到原版 ramdisk：报错 NO_STOCK_RAMDISK', async () => {
    const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'mgauto-'));
    try {
      await assert.rejects(
        magiskAuto.autoPatch({
          client: mockClient(), imageDir: path.join(tmp, 'nope'), runtimeDir: tmp, pollMs: 5,
        }),
        (e) => e.code === 'NO_STOCK_RAMDISK',
      );
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('等不到修补文件：超时报错 TIMEOUT（不是无限等）', async () => {
    const { tmp, imageDir, runtimeDir } = makeTmp();
    try {
      await assert.rejects(
        magiskAuto.autoPatch({
          client: mockClient({ patchedAtPoll: 9999 }), imageDir, runtimeDir,
          pollMs: 5, timeoutMs: 30,
        }),
        (e) => e.code === 'TIMEOUT',
      );
      assert.ok(!fs.existsSync(path.join(runtimeDir, 'ramdisk-magisk.img')), '超时不应留下半成品');
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  await test('launchArgs：修补好的文件存在才传 -ramdisk，否则返回 []（绝不影响开机）', () => {
    const { tmp, runtimeDir } = makeTmp();
    try {
      assert.deepStrictEqual(magiskAuto.launchArgs({ enabled: true, runtimeDir }), []);
      const dest = path.join(runtimeDir, 'ramdisk-magisk.img');
      fs.writeFileSync(dest, Buffer.alloc(1024));
      assert.deepStrictEqual(
        magiskAuto.launchArgs({ enabled: true, runtimeDir }),
        ['-ramdisk', dest],
      );
      assert.deepStrictEqual(magiskAuto.launchArgs({ enabled: false, runtimeDir }), []);
    } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
  });

  console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
  if (failed) process.exit(1);
})();
