'use strict';
/**
 * WinDroid v0.6.10 回归测试：安装失败报错弹窗（纯 Node，不需要 Electron）。
 *
 * 守住三件事：
 *   1. 报错弹窗是独立窗口：置顶、不自动消失，等用户点掉；
 *   2. 弹窗里直接给大白话：错误码是什么意思、为什么、照着哪几步修——
 *      内容就是手册 §6.2 的表，按错误码映射，不用用户再去翻手册；
 *   3. 安装失败的几条链路（install:error / 一键部署 / 启动器 / 启动应用）
 *      都走弹窗，不再只靠 6 秒就消失的 toast。
 *
 * 运行：node test/install-error-test.js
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
const main = read('src/main.js');
const appJs = read('src/ui/app.js');
const preload = read('src/preload.js');
const errorHtml = read('src/ui/error.html');
const { INSTALL_ERRORS, describeInstallError } = require('../src/core/install-errors');

console.log('\n[错误码映射 = 手册 §6.2]');

test('§6.2 的 15 个错误码都在映射表里，且每条都有意思/原因/修法', () => {
  const codes = [
    'INSTALL_FAILED_NO_MATCHING_ABIS', 'INSTALL_FAILED_OLDER_SDK',
    'INSTALL_PARSE_FAILED_NO_CERTIFICATES',
    'INSTALL_PARSE_FAILED_INCONSISTENT_CERTIFICATES',
    'INSTALL_FAILED_VERSION_DOWNGRADE', 'INSTALL_FAILED_INSUFFICIENT_STORAGE',
    'INSTALL_FAILED_INVALID_APK', 'INSTALL_FAILED_INVALID_URI',
    'INSTALL_FAILED_ALREADY_EXISTS', 'INSTALL_FAILED_UPDATE_INCOMPATIBLE',
    'INSTALL_FAILED_DEPRECATED_SDK_VERSION', 'INSTALL_FAILED_TEST_ONLY',
    'INSTALL_FAILED_MISSING_SHARED_LIBRARY', 'INSTALL_FAILED_USER_RESTRICTION',
    'INSTALL_FAILED_CONFLICTING_PROVIDER', 'INSTALL_FAILED_INTERNAL_ERROR',
  ];
  assert.equal(Object.keys(INSTALL_ERRORS).length, codes.length, '映射表条数不对');
  for (const code of codes) {
    const e = INSTALL_ERRORS[code];
    assert.ok(e, `缺 ${code}`);
    assert.ok(e.meaning && e.meaning.length > 5, `${code} 没有“是什么意思”`);
    assert.ok(e.why && e.why.length > 5, `${code} 没有“为什么”`);
    assert.ok(Array.isArray(e.fix) && e.fix.length > 0, `${code} 没有修法步骤`);
    assert.ok(e.fix.every((s) => s.length > 5), `${code} 有空的修法步骤`);
  }
});

test('describeInstallError 能从原始 adb 报错里抠出错误码', () => {
  const d = describeInstallError(
    'Failure [INSTALL_FAILED_INSUFFICIENT_STORAGE: Failed to extract native libraries]',
  );
  assert.equal(d.code, 'INSTALL_FAILED_INSUFFICIENT_STORAGE');
  assert.match(d.meaning, /空间不够/);
  assert.match(d.fix.join(' '), /设置/);
  assert.equal(describeInstallError('some random failure without a code'), null);
  assert.equal(describeInstallError(''), null);
});

test('映射表和手册 §6.2 的表一致（同一份内容，别两边各写一份改漏了）', () => {
  const manual = read('src/ui/manual.html');
  for (const code of Object.keys(INSTALL_ERRORS)) {
    assert.ok(manual.includes(code), `手册 §6.2 里缺 ${code}`);
  }
});

console.log('\n[报错弹窗：独立窗口，置顶，不自动消失]');

test('main.js：报错是独立 BrowserWindow，alwaysOnTop', () => {
  assert.match(main, /errorWindow = new BrowserWindow\(\{/);
  assert.match(main, /alwaysOnTop: true/);
  assert.match(main, /loadFile\(path\.join\(__dirname, 'ui', 'error\.html'\)\)/);
});

test('main.js：error:show 按错误码查表再发给弹窗', () => {
  assert.match(main, /ipcMain\.handle\('error:show'/);
  assert.match(main, /describeAppError\(/);
  assert.match(main, /webContents\.send\('error:show'/);
});

test('error.html：有意思/原因/修法三个区 + 原始报错折叠 + 点掉才关', () => {
  assert.ok(errorHtml.includes('id="errMeaning"'), '缺“是什么意思”区');
  assert.ok(errorHtml.includes('id="errWhy"'), '缺“为什么”区');
  assert.ok(errorHtml.includes('id="errFix"'), '缺修法步骤区');
  assert.ok(errorHtml.includes('id="errRaw"'), '缺原始报错');
  assert.ok(errorHtml.includes('id="btnClose"'), '缺关闭按钮');
  assert.ok(errorHtml.includes('id="btnManual"'), '缺“打开手册 §6.2”按钮');
  assert.ok(!/setTimeout\([^)]*close/i.test(errorHtml), '弹窗里有自动关闭的定时器');
});

test('error.html：脚本必须在外部文件——页面的 CSP 是 script-src \'self\'，内联 script 会被拦掉，弹窗永远是空的', () => {
  // v0.6.10 冒烟实测抓到：内联 <script> 被 CSP 拦，render() 一次都没跑过。
  assert.ok(!/<script>/.test(errorHtml), 'error.html 里还有内联 <script>，会被 CSP 拦掉');
  assert.ok(errorHtml.includes('<script src="error.js"></script>'), 'error.html 没引用 error.js');
  const js = fs.readFileSync(path.join(__dirname, '..', 'src', 'ui', 'error.js'), 'utf8');
  assert.ok(/function render\(d\)/.test(js), 'error.js 里没有 render()');
  assert.ok(/api\.on\('error:show'/.test(js), 'error.js 没监听 error:show');
});

test('preload 暴露 showError / closeError，error:show 在白名单里', () => {
  assert.match(preload, /showError: \(payload\) => invoke\('error:show'/);
  assert.match(preload, /closeError: \(\) => invoke\('error:close'\)/);
  assert.match(preload, /'settings:focus', 'settings:changed', 'error:show'/);
});

console.log('\n[安装失败的几条链路都走弹窗]');

test('install:error 不再弹 toast + 自动开手册，改走报错弹窗', () => {
  const m = appJs.match(/api\.on\('install:error', \(p\) => \{[\s\S]*?\n  \}\);/);
  assert.ok(m, 'install:error 监听器没了');
  assert.match(m[0], /showInstallError\(/);
  assert.ok(!/openManualForError/.test(m[0]), 'install:error 还在自动开手册');
  assert.ok(!/toast\(\{/.test(m[0]), 'install:error 还在弹 toast');
});

test('一键部署 / 启动器 / 启动应用失败也走报错弹窗', () => {
  assert.match(appJs, /function showInstallError\(title, body, raw\)/);
  assert.ok((appJs.match(/showInstallError\(/g) || []).length >= 5,
    'showInstallError 调用点太少（一键部署、启动器、启动应用都应走弹窗）');
});

test('报错文案四种语言都有', () => {
  for (const locale of ['zh-CN', 'en', 'pt-BR', 'ru']) {
    const catalog = JSON.parse(read(`src/locales/${locale}.json`));
    for (const key of ['error.title', 'error.dismiss', 'error.manual',
      'error.unknownMeaning', 'error.unknownWhy',
      'error.genericFix1', 'error.genericFix2', 'error.genericFix3']) {
      assert.ok(catalog[key], `${locale} 缺 ${key}`);
    }
  }
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
