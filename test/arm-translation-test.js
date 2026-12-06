'use strict';
/**
 * WinDroid v0.6.10 回归测试：ARM 翻译层探测 + 微信闪退（纯 Node）。
 *
 * 背景：微信装得上、一打开就闪退。根因是 Play 镜像的 abilist 只有
 * `x86_64,arm64-v8a`，没有 32 位 `armeabi-v7a`，微信启动时要加载的
 * 32 位 ARM 库翻译不了（日志 UnsatisfiedLinkError / dlopen failed）。
 *
 * 守住三件事：
 *   1. 开机时真的去问正在跑的运行时（abilist + 翻译层库文件），不在只看
 *      镜像文件在不在；结果显示在设置 → 运行时，用户不用猜；
 *   2. 启动闪退不再是静默闪退：报错弹窗按崩溃日志映射出大白话
 *      （什么意思 / 为什么 / 照着哪几步修），不用再翻手册；
 *   3. 手册 §6.3 有微信这一段。
 *
 * 运行：node test/arm-translation-test.js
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
const { describeAppError, describeLaunchCrash } = require('../src/core/install-errors');

console.log('\n[ARM 翻译层探测]');

test('adb 客户端有 armInfo()：查 abilist + 翻译层库文件', () => {
  const adb = read('src/core/adb.js');
  assert.match(adb, /async armInfo\(\)/);
  assert.match(adb, /getprop ro\.product\.cpu\.abilist/);
  assert.match(adb, /libndk_translation\.so/);
  assert.match(adb, /hasArm32: \/armeabi-v7a\/i\.test\(abilist\)/);
  assert.match(adb, /hasArm64: \/arm64-v8a\/i\.test\(abilist\)/);
});

test('engine.prepare() 开机时探测一次，停机失效重测；app:info 暴露给界面', () => {
  const engine = read('src/core/engine.js');
  assert.match(engine, /const info = await client\.armInfo\(\)/);
  assert.match(engine, /this\._armInfo = info/);
  assert.match(engine, /this\._armInfo = null;/);
  const main = read('src/main.js');
  assert.match(main, /arm: runtime\._armInfo \|\| null/);
});

test('设置 → 运行时显示 ARM 状态（32 位不可用要明说，微信闪退先看这里）', () => {
  const html = read('src/ui/index.html');
  assert.ok(html.includes('id="armStatus"'), '设置运行时面板缺 armStatus');
  const appJs = read('src/ui/app.js');
  assert.match(appJs, /const arm = info\.arm/);
  assert.match(appJs, /tr\('settings\.arm32Missing'/);
  assert.match(appJs, /tr\('settings\.armMissing'/);
  assert.match(appJs, /tr\('settings\.armReady'/);
  for (const locale of ['zh-CN', 'en', 'pt-BR', 'ru']) {
    const catalog = JSON.parse(read(`src/locales/${locale}.json`));
    for (const key of ['settings.armReady', 'settings.arm32Missing', 'settings.armMissing']) {
      assert.ok(catalog[key], `${locale} 缺 ${key}`);
    }
  }
});

console.log('\n[启动闪退进报错弹窗]');

test('describeLaunchCrash：32 位库缺失（微信）有专属解释', () => {
  const d = describeLaunchCrash(
    'java.lang.UnsatisfiedLinkError: dlopen failed: library "libwechatcommon.so" not found',
  );
  assert.ok(d, '没认出 UnsatisfiedLinkError');
  assert.match(d.meaning, /原生库/);
  assert.match(d.why, /32 位/);
  assert.ok(d.fix.length >= 2 && /Google 环境|Play/.test(d.fix.join(' ')), '修法没提 Google 环境开关');
});

test('describeLaunchCrash：翻译层崩溃（DoBadTrampoline / houdini）有解释', () => {
  const d = describeLaunchCrash(
    'FATAL EXCEPTION: main\nDoBadTrampoline: libndk_translation fault',
  );
  assert.ok(d, '没认出 DoBadTrampoline');
  assert.match(d.meaning, /ARM 翻译层/);
  assert.ok(d.fix.some((s) => /一键完成/.test(s)), '修法没提“一键完成”重启');
});

test('describeAppError：安装码优先，闪退其次，互不抢', () => {
  const install = describeAppError('Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE]');
  assert.equal(install.code, 'INSTALL_FAILED_INSUFFICIENT_STORAGE');
  const crash = describeAppError('SIGABRT in libndk_translation');
  assert.equal(crash.code, 'APP_CRASHED');
  assert.equal(describeAppError('some random log line'), null);
});

test('main.js 报错弹窗用 describeAppError（不只是安装码）', () => {
  assert.match(read('src/main.js'), /describeAppError\(/);
});

console.log('\n[手册 §6.3 有微信]');

test('手册 §6.3 写清了微信 32 位库闪退 + 三步走法（中英）', () => {
  for (const [name, file] of [['zh', 'src/ui/manual.html'], ['en', 'src/ui/manual.en.html']]) {
    const doc = read(file);
    assert.ok(/微信|WeChat/.test(doc), `${name}: 手册没提微信`);
    assert.ok(/armeabi-v7a/.test(doc), `${name}: 手册没写 32 位 armeabi-v7a`);
    assert.ok(/UnsatisfiedLinkError/.test(doc), `${name}: 手册没写 UnsatisfiedLinkError`);
  }
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
