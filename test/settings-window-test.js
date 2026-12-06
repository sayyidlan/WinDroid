'use strict';
/**
 * WinDroid v0.6.10 回归测试（纯 Node，不需要 Electron）。
 *
 * 守住四件事：
 *   1. 设置是独立窗口：主进程建 settingsWindow（自己的标题栏和 ×），
 *      渲染层按 ?win=settings 只显示设置，不再用主窗口里的遮罩；
 *   2. “需要部署”徽标能点：标题栏拖拽区里它必须是 no-drag，否则点击
 *      会被当成拖窗口吞掉（v0.6.9 的真凶）；且只有一个点击处理；
 *   3. 改完要重启的设置会自动重启：app:restart 真的 relaunch，
 *      关掉设置窗口时触发；
 *   4. 设置页脚不再是光秃秃的方形条：圆角 + 主题色，带重启提示。
 *
 * 运行：node test/settings-window-test.js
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
const css = read('src/ui/style.css');
const html = read('src/ui/index.html');

console.log('\n[设置独立窗口]');

test('main.js：设置是独立 BrowserWindow，有自己的标题栏和图标', () => {
  assert.match(main, /settingsWindow = new BrowserWindow\(\{/);
  assert.match(main, /title: 'WinDroid 设置'/);
  assert.match(main, /loadFile\(path\.join\(__dirname, 'ui', 'index\.html'\), \{ query: \{ win: 'settings' \} \}\)/);
});

test('main.js：settings:open / settings:close 通道存在', () => {
  assert.match(main, /ipcMain\.handle\('settings:open'/);
  assert.match(main, /ipcMain\.handle\('settings:close'/);
  assert.match(main, /function openSettingsWindow\(focus\)/);
});

test('渲染层：设置窗口按 ?win=settings 只显示设置', () => {
  assert.match(appJs, /IS_SETTINGS_WIN = new URLSearchParams\(location\.search\)\.get\('win'\) === 'settings'/);
  assert.match(appJs, /if \(IS_SETTINGS_WIN\) \{ await initSettingsWindow\(\); return; \}/);
  assert.match(appJs, /async function initSettingsWindow\(\)/);
  assert.match(css, /body\.settings-win #settingsMask \{/);
  assert.match(css, /body\.settings-win \.titlebar,\s*\nbody\.settings-win \.shell \{ display: none !important; \}/);
});

test('渲染层：主窗口打开设置走 IPC，不再弹遮罩', () => {
  assert.match(appJs, /async function openSettings\(focus\) \{\n  await api\.openSettingsWindow\(focus \|\| null\);/);
  assert.ok(!/openSettings\(\) \{\n  state\.settings = await api\.getSettings\(\)/.test(appJs),
    'openSettings 还在主窗口里铺设置面板');
});

test('渲染层：定位（运行时/性能/文件/自检）由设置窗口自己执行', () => {
  assert.match(appJs, /function focusInSettingsWindow\(focus\)/);
  assert.match(appJs, /api\.on\('settings:focus'/);
  assert.match(appJs, /api\.openSettingsWindow\('runtime'\)/);
  assert.match(appJs, /openSettings\('perf'\)/);
  assert.match(appJs, /openSettings\('files'\)/);
});

test('主进程：设置改了就广播给所有窗口，主窗口同步主题', () => {
  assert.match(main, /w\.webContents\.send\('settings:changed'/);
  assert.match(appJs, /api\.on\('settings:changed'/);
  assert.match(preload, /'settings:focus', 'settings:changed'/);
});

console.log('\n[“需要部署”徽标能点]');

test('CSS：徽标在拖拽区里必须是 no-drag，否则点击被当成拖窗口吞掉', () => {
  const brandTag = css.match(/\.brand-tag \{[^}]*\}/g) || [];
  assert.ok(brandTag.some((r) => /-webkit-app-region:\s*no-drag/.test(r)),
    '.brand-tag 没有 -webkit-app-region: no-drag');
  assert.match(css, /\.brand \{[^}]*-webkit-app-region:\s*no-drag/);
});

test('app.js：engineTag 只有一个点击处理（之前两个打架）', () => {
  const hits = appJs.match(/\$\('engineTag'\)\?\.addEventListener\('click'|\$\('engineTag'\)\.addEventListener\('click'/g) || [];
  assert.equal(hits.length, 1, `engineTag 点击处理有 ${hits.length} 个，应为 1 个`);
  assert.match(appJs, /jumpToRuntime\(\)\.catch/);
});

test('preload 暴露 openSettingsWindow / closeSettingsWindow', () => {
  assert.match(preload, /openSettingsWindow: \(focus\) => invoke\('settings:open'/);
  assert.match(preload, /closeSettingsWindow: \(\) => invoke\('settings:close'\)/);
});

console.log('\n[改完设置自动重启]');

test('main.js：app:restart 真的重起（以前只 quit 不 relaunch，点了就直接退出）', () => {
  const i = main.indexOf("ipcMain.handle('app:restart'");
  assert.ok(i >= 0, 'app:restart 处理器没了');
  const block = main.slice(i, i + 600);
  // 处理器调 relaunchApp() 助手；助手里再调 app.relaunch()。
  assert.match(block, /relaunchApp\(\)/);
  const helper = main.match(/function relaunchApp\(\) \{[\s\S]*?\n\}/);
  assert.ok(helper && /app\.relaunch\(\)/.test(helper[0]), 'relaunchApp 助手里没有 app.relaunch()');
});

test('main.js：关掉设置窗口时，有“要重启”的改动就自动重启', () => {
  assert.match(main, /settingsRestartPending/);
  assert.match(main, /function needsAppRestart\(patch\)/);
  assert.match(main, /patch\.engine && patch\.engine\.softwareUi !== undefined/);
  assert.match(main, /setTimeout\(relaunchApp, 1200\)/);
});

test('设置页脚有重启提示位，不再只有一句“立即生效”', () => {
  assert.ok(html.includes('id="restartHint"'), '页脚缺 restartHint');
  assert.match(appJs, /function updateRestartHint\(show\)/);
  for (const locale of ['zh-CN', 'en', 'pt-BR', 'ru']) {
    const catalog = JSON.parse(read(`src/locales/${locale}.json`));
    assert.ok(catalog['settings.restartHint'], `${locale} 缺 settings.restartHint`);
    assert.ok(catalog['settings.restarting'], `${locale} 缺 settings.restarting`);
  }
});

console.log('\n[设置页脚样式]');

test('页脚是卡片的一部分：底角圆角 + 主题色，不再是光秃秃的方形条', () => {
  assert.match(css, /\.modal-foot \{[^}]*border-radius: 0 0 var\(--r-lg\) var\(--r-lg\);/s);
  assert.match(css, /#restartHint \{ color: var\(--brand-ink\); font-weight: 600; \}/);
});

test('版本号已是 0.6.13', () => {
  assert.equal(JSON.parse(read('package.json')).version, '0.6.13');
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
