'use strict';
/**
 * WinDroid v0.6.10 回归测试：AVD 从 apkstart 改名 windroid（纯 Node）。
 *
 * 守住三件事：
 *   1. 新 AVD 叫 windroid：模拟器窗口标题变成 "Android Emulator - windroid:5554"，
 *      adb 设备名不变（emulator-5554），快照名跟着 AVD 名走；
 *   2. 旧版迁移：第一次启动把整个 apkstart.avd 目录搬到 windroid.avd
 *      （带已装应用、带快照），搬不动就先用旧名、绝不悄悄建空 AVD 丢数据；
 *   3. 别处不再写死旧名：重置数据、磁盘清理、残留快照扫描都跟新名走，
 *      但清理时永远不碰没搬完的旧目录。
 *
 * 运行：node test/avd-name-test.js
 */
const assert = require('assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');

let passed = 0;
let failed = 0;
function test(name, fn) {
  try { fn(); passed++; console.log(`  ✓ ${name}`); }
  catch (e) { failed++; console.error(`  ✗ ${name}\n    ${e.message}`); }
}

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const emu = require('../src/core/emulator');

console.log('\n[AVD 新名字]');

test('AVD 名与快照名都是 windroid', () => {
  assert.equal(emu.AVD_NAME, 'windroid');
  assert.equal(emu.SNAPSHOT_NAME, 'windroid');
  assert.equal(emu.LEGACY_AVD_NAME, 'apkstart');
});

test('emulator.js：启动参数用新名（-avd windroid / -snapshot windroid）', () => {
  const src = read('src/core/emulator.js');
  assert.match(src, /'-avd', this\.avdName/);
  assert.match(src, /args\.push\('-snapshot', this\.snapshotName\)/);
  assert.match(src, /`AvdId=\$\{this\.avdName\}`/);
});

test('engine.js 重置数据用当前 AVD 名，不再写死 apkstart.avd', () => {
  const src = read('src/core/engine.js');
  assert.match(src, /this\.emulator\.avdName \|\| 'windroid'/);
  assert.ok(!/path\.join\(this\.provisioner\.paths\(\)\.avdHome, 'apkstart\.avd'\)/.test(src),
    'resetAndroidData 还在写死 apkstart.avd');
});

test('layers.js：磁盘清理默认保护 windroid.avd，且永远不碰没搬完的旧目录', () => {
  const src = read('src/core/layers.js');
  assert.match(src, /keepAvd = 'windroid\.avd'/);
  assert.match(src, /e\.name === 'apkstart\.avd'/);
});

test('leftovers.js：残留快照扫描跟当前 AVD 名走', () => {
  const src = read('src/core/leftovers.js');
  assert.match(src, /effectiveAvdName\(avdHome\)/);
  assert.match(src, /if \(e\.name === avdName\) continue;/);
});

console.log('\n[旧版迁移]');

test('migrateLegacyAvd：旧目录整个搬过去，带快照、清掉旧 .ini', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wd-avd-'));
  const legacy = path.join(tmp, 'apkstart.avd');
  fs.mkdirSync(path.join(legacy, 'snapshots', 'apkstart'), { recursive: true });
  fs.writeFileSync(path.join(legacy, 'config.ini'), 'AvdId=apkstart\n');
  fs.writeFileSync(path.join(legacy, 'snapshots', 'apkstart', 'snapshot.pb'), 'x');
  fs.writeFileSync(path.join(tmp, 'apkstart.ini'), 'avd.ini.encoding=UTF-8\npath=' + legacy + '\n');
  const name = emu.migrateLegacyAvd(tmp);
  assert.equal(name, 'windroid');
  assert.ok(fs.existsSync(path.join(tmp, 'windroid.avd', 'config.ini')), 'config.ini 没搬过去');
  assert.ok(fs.existsSync(path.join(tmp, 'windroid.avd', 'snapshots', 'windroid', 'snapshot.pb')),
    '快照目录没改名（-snapshot windroid 会找不到它）');
  assert.ok(!fs.existsSync(path.join(tmp, 'apkstart.avd')), '旧目录还在');
  assert.ok(!fs.existsSync(path.join(tmp, 'apkstart.ini')), '旧 .ini 还在');
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('migrateLegacyAvd：没有旧版 / 已搬过都直接返回 windroid', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wd-avd-'));
  assert.equal(emu.migrateLegacyAvd(tmp), 'windroid');
  fs.mkdirSync(path.join(tmp, 'windroid.avd'));
  assert.equal(emu.migrateLegacyAvd(tmp), 'windroid');
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('effectiveAvdName：只有旧版在时先认旧版（迁移失败那次开机别建空 AVD）', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wd-avd-'));
  assert.equal(emu.effectiveAvdName(tmp), 'windroid');
  fs.mkdirSync(path.join(tmp, 'apkstart.avd'));
  assert.equal(emu.effectiveAvdName(tmp), 'apkstart');
  fs.mkdirSync(path.join(tmp, 'windroid.avd'));
  assert.equal(emu.effectiveAvdName(tmp), 'windroid');
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('自检探针：快照检查跟当前 AVD 名走', () => {
  const probe = read('src/core/autodebug-probe.js');
  assert.match(probe, /const avdName = effectiveAvdName\(paths\.avdHome\)/);
  assert.match(probe, /inspectSnapshot\(paths\.avdHome, avdName, avdName\)/);
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
