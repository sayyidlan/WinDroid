'use strict';
/**
 * WinDroid v0.6.12 回归测试：adb 下载失败的真实原因 + 设置窗口「一键完成」死按钮。
 *
 * 背景：用户机器上 adb 反复报「解压后无法运行，请检查是否被杀毒软件拦截」，
 * 但 Defender 隔离区里什么都没有、点「重新下载」也没用。旧代码的问题：
 *   1. adbVersion() 丢了 spawn 的真实错误，只剩一句猜测是杀毒软件；
 *   2. 30 秒缓存中毒：checkEnv() 在下载前探过一次（文件还不存在，结论失败），
 *      解压完 30 秒内再探直接返回旧失败，新文件一次都没被跑过；
 *   3. 解压前不验包：缺 DLL 的安装包解完才在最后一步露馅（0xc0000135）。
 * 另一个 bug：设置搬成独立窗口后 initSettingsWindow() 没调 bindEvents()，
 * 「一键完成」按钮根本没绑 handler，点了毫无反应。
 *
 * 运行：node test/adb-probe-test.js
 */
const assert = require('assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const { probeExecutable, MIN_SIZE, isLockError } = require('../src/core/provision');

let passed = 0;
let failed = 0;
const failures = [];
async function test(name, fn) {
  try { await fn(); passed++; console.log(`  ✓ ${name}`); }
  catch (e) { failed++; failures.push(name); console.error(`  ✗ ${name}\n    ${e.message}`); }
}

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'windroid-adb-probe-'));
function fakeExe(name, body) {
  const p = path.join(tmp, name);
  fs.writeFileSync(p, `#!/bin/sh\n${body}\n`);
  fs.chmodSync(p, 0o755);
  return p;
}

async function main() {
  console.log('\n[adb 探针 · 真实原因]');
  const good = fakeExe('adb-good', 'echo "Android Debug Bridge version 1.0.41"');
  const failing = fakeExe('adb-fail', 'echo "something broke" >&2\nexit 3');
  const slow = fakeExe('adb-slow', 'sleep 2');
  const empty = path.join(tmp, 'adb-empty');
  fs.writeFileSync(empty, '');

  await test('文件不存在 → missing，detail 说清路径', async () => {
    const r = await probeExecutable(path.join(tmp, 'no-such-adb'));
    assert.equal(r.ok, false);
    assert.equal(r.reason, 'missing');
    assert(r.detail.includes('找不到文件'));
  });
  await test('0 字节文件 → empty', async () => {
    const r = await probeExecutable(empty);
    assert.equal(r.ok, false);
    assert.equal(r.reason, 'empty');
  });
  await test('能跑出版本号 → ok', async () => {
    const r = await probeExecutable(good, ['version']);
    assert.equal(r.ok, true);
    assert(r.stdout.includes('1.0.41'));
  });
  await test('退出码 3 + stderr → spawn-failed，detail 带退出码和 stderr', async () => {
    const r = await probeExecutable(failing, ['version']);
    assert.equal(r.ok, false);
    assert.equal(r.reason, 'spawn-failed');
    assert(r.detail.includes('3'), `detail 应带退出码 3，实际：${r.detail}`);
    assert(r.detail.includes('something broke'), `detail 应带 stderr，实际：${r.detail}`);
  });
  await test('10 秒（这里用短超时）跑不完 → timeout', async () => {
    const r = await probeExecutable(slow, ['version'], { timeout: 100 });
    assert.equal(r.ok, false);
    assert.equal(r.reason, 'timeout');
  });
  await test('win32 下缺 DLL → missing-dlls，detail 点名缺哪个 DLL', async () => {
    const exe = fakeExe('adb.exe', 'echo "Android Debug Bridge version 1.0.41"');
    const r = await probeExecutable(exe, ['version'], { platform: 'win32', dlls: ['AdbWinApi.dll', 'AdbWinUsbApi.dll'] });
    assert.equal(r.ok, false);
    assert.equal(r.reason, 'missing-dlls');
    assert(r.detail.includes('AdbWinApi.dll'), `detail 应点名 DLL，实际：${r.detail}`);
  });
  await test('win32 下 DLL 齐全 → 继续跑并返回 ok', async () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'windroid-adb-dll-'));
    const exe = path.join(dir, 'adb.exe');
    fs.writeFileSync(exe, '#!/bin/sh\necho "Android Debug Bridge version 1.0.41"\n');
    fs.chmodSync(exe, 0o755);
    fs.writeFileSync(path.join(dir, 'AdbWinApi.dll'), 'x');
    fs.writeFileSync(path.join(dir, 'AdbWinUsbApi.dll'), 'x');
    const r = await probeExecutable(exe, ['version'], { platform: 'win32', dlls: ['AdbWinApi.dll', 'AdbWinUsbApi.dll'] });
    assert.equal(r.ok, true);
    fs.rmSync(dir, { recursive: true, force: true });
  });
  await test('非 win32 下不查 DLL（Linux 机器上也不会误报）', async () => {
    const r = await probeExecutable(good, ['version'], { platform: 'linux', dlls: ['AdbWinApi.dll'] });
    assert.equal(r.ok, true);
  });

  console.log('\n[installAdb 流程 · 先停进程、验包、清缓存]');
  const provSrc = read('src/core/provision.js');
  await test('installAdb 下载前先清缓存（解开 30 秒缓存中毒）', async () => {
    const fn = provSrc.slice(provSrc.indexOf('async installAdb('), provSrc.indexOf('async installAdb(') + 1200);
    assert(fn.includes('invalidateAdbCache'), 'installAdb 开头应调用 invalidateAdbCache');
  });
  await test('installAdb 解压前先停占锁进程（不再先撞 EBUSY 再处理）', async () => {
    const body = provSrc.slice(provSrc.indexOf('async installAdb('), provSrc.indexOf('async installAdb(') + 3000);
    const stopAt = body.indexOf('_stopLockingProcesses');
    const extractAt = body.indexOf('extractZip');
    assert(stopAt > 0 && extractAt > 0 && stopAt < extractAt, '应先停进程再解压');
  });
  await test('installAdb 解压前验包、解压后验落盘，缺 DLL 直接说包不完整', async () => {
    const body = provSrc.slice(provSrc.indexOf('async installAdb('), provSrc.indexOf('async installAdb(') + 4000);
    assert(body.includes('verifyPlatformToolsZip(zipPath)'), '应调用 verifyPlatformToolsZip');
    assert(body.includes('checkPlatformToolsOnDisk'), '应调用 checkPlatformToolsOnDisk');
    assert(body.includes('adb 安装包不完整') || provSrc.includes('adb 安装包不完整'), '缺件时应说包不完整');
  });
  await test('最终报错带真实 detail，不再只赖杀毒软件', async () => {
    assert(provSrc.includes('adb 解压后无法运行：${v.detail'), '最终错误应拼真实 detail');
    const body = provSrc.slice(provSrc.indexOf('async installAdb('), provSrc.indexOf('async installAdb(') + 4000);
    assert(!body.includes('请检查是否被杀毒软件拦截'), 'installAdb 里不应再有“请检查是否被杀毒软件拦截”');
  });
  await test('adbVersion 失败时返回 reason/detail（不再只剩 ok:false）', async () => {
    assert(provSrc.includes("reason: lastProbe ? lastProbe.reason"), 'adbVersion 应透传 probe 的 reason');
    assert(provSrc.includes('no-version'), 'adbVersion 应区分“跑起来了但没版本号”');
  });
  // v0.6.13：8MB 是错的——Google 现在的 platform-tools zip 只有 7.8MB
  // （2026-11-16 版实测 8,188,601 字节，zip 完整），8MB 下限会把每个完整包
  // 都判成「下载不完整」。下限只要拦住明显截断的包就行，真正的完整性由
  // verifyPlatformToolsZip + 落盘校验 + adbVersion 探查保证。
  await test('adb 安装包最小尺寸在 1MB~8,188,601 字节之间（不误判完整包）', async () => {
    assert(MIN_SIZE.adb >= 1024 * 1024, `MIN_SIZE.adb 太小，拦不住截断包：${MIN_SIZE.adb}`);
    assert(MIN_SIZE.adb < 8188601, `MIN_SIZE.adb ≥ 真实包大小，会误判每个完整包：${MIN_SIZE.adb}`);
  });
  await test('EBUSY/EPERM/EACCES 仍被识别为占锁错误', async () => {
    assert(isLockError({ code: 'EBUSY' }));
    assert(isLockError({ code: 'EPERM' }));
    assert(!isLockError({ code: 'ENOSPC' }));
  });

  console.log('\n[设置窗口 · 一键完成死按钮]');
  const appSrc = read('src/ui/app.js');
  await test('initSettingsWindow 调用 bindDeploy（一键完成等按钮有 handler）', async () => {
    const fn = appSrc.slice(appSrc.indexOf('async function initSettingsWindow'), appSrc.indexOf('async function initSettingsWindow') + 2000);
    assert(fn.includes('bindDeploy()'), 'initSettingsWindow 必须调用 bindDeploy');
  });
  await test('bindDeploy 给 btnDeployAll 绑 deployAll', async () => {
    const fn = appSrc.slice(appSrc.indexOf('function bindDeploy'), appSrc.indexOf('function bindDeploy') + 1200);
    assert(fn.includes("$('btnDeployAll')?.addEventListener('click', deployAll)"), 'btnDeployAll 应绑 deployAll');
    assert(fn.includes('btnMarkInstalled'), 'btnMarkInstalled 也应有 handler');
    assert(fn.includes('setupSteps'), 'setupSteps 也应有 handler');
  });
  await test('bindEvents 也调用 bindDeploy（主窗口不受影响）', async () => {
    // 注意：bindDeploy 的定义在 bindEvents 之前，slice 只能往后截。
    const fn = appSrc.slice(appSrc.indexOf('function bindEvents'), appSrc.indexOf('function bindEvents') + 4000);
    assert(fn.includes('bindDeploy();'), 'bindEvents 应复用 bindDeploy');
  });
  await test('deployAll 忙状态卡住时不再静默 return（会提示并清掉卡住的状态）', async () => {
    const fn = appSrc.slice(appSrc.indexOf('async function deployAll'), appSrc.indexOf('async function deployAll') + 800);
    assert(fn.includes('setStepBusy(state.setupBusy, false)'), '忙状态卡住时应清掉它');
    assert(fn.includes('toast('), '忙状态卡住时应给用户一句提示');
    assert(fn.includes('api.autoDeploy({ force: true })'), '一键完成应走 autoDeploy 且绕过失败冷却');
  });

  fs.rmSync(tmp, { recursive: true, force: true });
  console.log(`\n[adb-probe] ${passed} 通过，${failed} 失败${failed ? `：${failures.join('；')}` : ''}`);
  process.exit(failed ? 1 : 0);
}

main().catch((e) => { console.error(e); process.exit(1); });
