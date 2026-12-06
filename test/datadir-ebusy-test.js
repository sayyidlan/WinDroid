'use strict';
/**
 * WinDroid v0.6.11 回归测试：数据目录搬迁 + 下载 EBUSY（纯 Node，不需要 Electron）。
 *
 * 守住三件事（v0.6.10 用户截图暴露的）：
 *   1. 数据目录从 %APPDATA%\apkstart 搬到 %APPDATA%\windroid：
 *      老目录在就整目录 rename 过去，搬不动就继续用老目录、绝不丢数据；
 *      用户界面上永远看不到 apkstart（展示路径一律经 displayPath 改写），
 *      且 ApkStartShared 这类名字不受影响；
 *   2. 下载/替换运行时不再被正在运行的 adb.exe 顶成 EBUSY：
 *      占锁错误先停进程（adb kill-server + taskkill）、等一等再重试，
 *      三次都失败时给人话而不是把原始 EBUSY 和路径甩给用户；
 *   3. 安卓内共享目录 /sdcard/ApkStartShared → /sdcard/WinDroidShared，
 *      旧目录里的文件一次性搬过去，不丢。
 *
 * 运行：node test/datadir-ebusy-test.js
 */
const assert = require('assert/strict');
const fs = require('fs');
const path = require('path');

let passed = 0;
let failed = 0;
function test(name, fn) {
  try { fn(); passed++; console.log(`  ✓ ${name}`); }
  catch (e) { failed++; console.error(`  ✗ ${name}\n    ${e.message}`); }
}

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');
const store = require('../src/core/store');
const { isLockError } = require('../src/core/provision');

console.log('\n[数据目录 · 搬迁与展示]');

test('默认数据目录是 windroid，不是 apkstart', () => {
  const dir = store.DEFAULT_DATA_DIR;
  assert(typeof dir === 'string' && dir.length > 0, 'DEFAULT_DATA_DIR 应有值');
  assert(dir.endsWith('windroid') || dir.endsWith('WinDroid'), `默认目录应以 windroid 结尾，实际 ${dir}`);
  assert(!/apkstart/i.test(dir), '默认目录不应再含 apkstart');
});

test('老目录搬迁逻辑在：整目录 rename，搬不动就留守老目录', () => {
  const src = read('src/core/store.js');
  assert(/function pickDefaultDataDir/.test(src), '应有 pickDefaultDataDir');
  assert(/fs\.renameSync\(legacy, next\)/.test(src), '老目录在、新目录不在时应整目录 rename');
  assert(/return \{ dir: legacy, legacy: true \}/.test(src), '搬不动时应留守老目录并标记 legacy');
  assert(/legacyHasData/.test(src), '两边都在时应按老目录有没有 settings.json 决定用谁');
});

test('displayPath 把 apkstart 改写成 windroid，且只认完整目录段', () => {
  const dp = store.displayPath;
  assert(typeof dp === 'function', 'store 应导出 displayPath');
  const a = dp('C:\\Users\\Sayyid\\AppData\\Roaming\\apkstart\\runtime\\platform-tools\\adb.exe');
  assert(a.includes('windroid') && !/apkstart/i.test(a), `应改写为 windroid，实际 ${a}`);
  const b = dp('C:\\Users\\Sayyid\\AppData\\Roaming\\apkstart');
  assert(b.endsWith('windroid'), '末尾的 apkstart 也应改写');
  const c = dp('C:\\Users\\Sayyid\\ApkStartShared');
  assert(c === 'C:\\Users\\Sayyid\\ApkStartShared', `ApkStartShared 不应被改写，实际 ${c}`);
  const d = dp('/sdcard/ApkStartShared');
  assert(d === '/sdcard/ApkStartShared', '安卓内共享目录名不应被 displayPath 改写');
});

test('界面拿到的都是展示路径：dataDirInfo 带 Display 变体', () => {
  const info = store.dataDirInfo();
  assert(typeof info.dataDirDisplay === 'string', 'dataDirInfo 应有 dataDirDisplay');
  assert(!/apkstart/i.test(info.dataDirDisplay || ''), '展示路径不应含 apkstart');
  assert(!/apkstart/i.test(info.defaultDirDisplay || ''), '默认目录展示路径不应含 apkstart');
});

test('主进程把展示路径交给界面，真实路径只留给程序用', () => {
  const main = read('src/main.js');
  assert(/dataDirDisplay/.test(main), 'app:info 应给界面 dataDirDisplay');
  assert(/runtimeDirDisplay/.test(main), 'app:info 应给界面 runtimeDirDisplay');
  assert(/avdDirDisplay/.test(main), 'runtime:dataInfo 应给界面 avdDirDisplay');
  assert(/displayPath\(store\.DATA_DIR\)/.test(main), 'app:removeSelf 的提示应用 displayPath');
  assert(/displayPath\(alert\.pointer\)/.test(main), '数据目录警告里的指针路径应用 displayPath');
});

test('语言包里没有任何 apkstart 路径', () => {
  for (const f of ['src/locales/zh-CN.json', 'src/locales/en.json', 'src/locales/pt-BR.json', 'src/locales/ru.json']) {
    assert(!/apkstart/i.test(read(f)), `${f} 不应含 apkstart`);
  }
  for (const f of fs.readdirSync(path.join(ROOT, 'src/i18n'))) {
    assert(!/apkstart/i.test(read('src/i18n/' + f)), `src/i18n/${f} 不应含 apkstart`);
  }
});

console.log('\n[数据目录 · 共享目录改名]');

test('安卓内共享目录默认是 /sdcard/WinDroidShared，且老值自动迁移', () => {
  const src = read('src/core/store.js');
  assert(src.includes("deviceSharedDir: '/sdcard/WinDroidShared'"), '默认共享目录应是 /sdcard/WinDroidShared');
  assert(src.includes("if (s.deviceSharedDir === '/sdcard/ApkStartShared')"), '已保存的老值应在读设置时迁移');
  const sharer = read('src/core/sharer.js');
  assert(/oldRemote = '\/sdcard\/ApkStartShared'/.test(sharer), 'sharer 应知道旧的安卓内目录');
  assert(/mv old/.test(sharer) || /mv /.test(sharer), 'sharer 应把旧目录文件搬到新目录');
});

console.log('\n[下载 · EBUSY 占锁重试]');

test('isLockError 只认占锁类错误', () => {
  assert(isLockError({ code: 'EBUSY' }) === true, 'EBUSY 应算占锁');
  assert(isLockError({ code: 'EPERM' }) === true, 'EPERM 应算占锁');
  assert(isLockError({ code: 'EACCES' }) === true, 'EACCES 应算占锁');
  assert(isLockError({ code: 'ENOENT' }) === false, 'ENOENT 不应算占锁');
  assert(isLockError({ code: 'ENOSPC' }) === false, '磁盘满不应算占锁');
  assert(isLockError(null) === false, '无错误对象不应算占锁');
});

test('extractZip 占锁时先停进程、等一等再重试，共 3 次', () => {
  const src = read('src/core/provision.js');
  assert(/for \(let attempt = 0; attempt < 3/.test(src), 'extractZip 应有 3 次重试循环');
  assert(/_stopLockingProcesses\(\)/.test(src), '重试前应停占锁进程');
  assert(/1000 \* attempt/.test(src), '重试应按次数递增等待');
  assert(/if \(!isLockError\(e\) \|\| attempt === 2\) break/.test(src), '非占锁错误应立即抛出，不重试');
});

test('占锁重试耗尽后给人话，不甩原始 EBUSY 和路径', () => {
  const src = read('src/core/provision.js');
  const start = src.indexOf('文件正被占用，替换失败');
  assert(start !== -1, '应有占锁耗尽的人话报错');
  const msg = src.slice(start, src.indexOf("');", start));
  assert(!/EBUSY/.test(msg), '人话报错里不应出现 EBUSY');
  assert(!/apkstart/i.test(msg), '人话报错里不应出现 apkstart 路径');
  assert(/请先关掉 WinDroid/.test(msg), '人话报错应告诉用户先关掉正在运行的应用');
  assert(/重启一次电脑/.test(msg), '人话报错应给重启电脑的兜底');
});

test('停占锁进程会先杀 adb 再杀模拟器（Windows 上）', () => {
  const src = read('src/core/provision.js');
  const start = src.indexOf('async _stopLockingProcesses');
  assert(start !== -1, '应有 _stopLockingProcesses');
  const body = src.slice(start, start + 1400);
  assert(/\['kill-server'\]/.test(body), '应先让 adb server 自己退出（kill-server）');
  assert(/taskkill/.test(body) && /adb\.exe/.test(body), '应 taskkill 掉 adb.exe');
  assert(/emulator\.exe/.test(body), '应 taskkill 掉 emulator.exe');
  assert(/qemu-system-x86_64\.exe/.test(body), '应 taskkill 掉 qemu 进程');
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
