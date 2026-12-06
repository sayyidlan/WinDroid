'use strict';
/**
 * WinDroid v0.6.12 回归测试：主题换了，标题栏也要跟着换。
 *
 * 根因：主窗口的 titleBarOverlay（顶部那条放最小化/最大化/关闭的原生区域）
 * 只在建窗口时按当时主题设一次；之后换主题只改网页 CSS，标题栏永远是旧颜色
 * （默认纯黑）。修法：settings:set 收到 theme 改动时主进程立即重设 overlay
 * + 底色；跟随系统（auto）时系统深浅一切换也重设。另加两处用户要的：
 *   1. 首次引导第 1 步就能选主题；
 *   2. 设置里主题旁边有个显眼的「重启应用」按钮（万一标题栏没跟上，一点就好）。
 *
 * 运行：node test/theme-titlebar-test.js
 */
const assert = require('assert/strict');
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

let passed = 0;
let failed = 0;
const failures = [];
function test(name, fn) {
  try { fn(); passed++; console.log(`  ✓ ${name}`); }
  catch (e) { failed++; failures.push(name); console.error(`  ✗ ${name}\n    ${e.message}`); }
}

const mainSrc = read('src/main.js');
const appSrc = read('src/ui/app.js');
const obHtml = read('src/ui/onboarding.html');
const obJs = read('src/ui/onboarding.js');
const indexHtml = read('src/ui/index.html');
const obCss = read('src/ui/onboarding.css');

console.log('\n[标题栏跟随主题 · 主进程]');
test('有 applyThemeToWindows：主窗口重设 titleBarOverlay + 底色', () => {
  assert(mainSrc.includes('function applyThemeToWindows()'), '应定义 applyThemeToWindows');
  const fn = mainSrc.slice(mainSrc.indexOf('function applyThemeToWindows()'), mainSrc.indexOf('function applyThemeToWindows()') + 1200);
  assert(fn.includes('setTitleBarOverlay'), '应调 setTitleBarOverlay');
  assert(fn.includes('setBackgroundColor'), '应调 setBackgroundColor');
  assert(fn.includes('symbolColor'), '亮色主题下窗口控制符号也要换深色');
});
test('settings:set 收到 theme 改动时立即重设标题栏', () => {
  const fn = mainSrc.slice(mainSrc.indexOf("ipcMain.handle('settings:set'"), mainSrc.indexOf("ipcMain.handle('settings:set'") + 2500);
  assert(fn.includes('applyThemeToWindows()'), 'settings:set 应在 theme 变化时调 applyThemeToWindows');
  assert(fn.includes('patch.theme !== undefined'), '只有 theme 真的变了才重设');
});
test('跟随系统（auto）时系统深浅一切换也重设标题栏', () => {
  assert(mainSrc.includes("nativeTheme.on('updated'"), '应监听 nativeTheme updated');
  const fn = mainSrc.slice(mainSrc.indexOf("nativeTheme.on('updated'"), mainSrc.indexOf("nativeTheme.on('updated'") + 400);
  assert(fn.includes('auto'), '只在 auto 模式下跟随系统');
  assert(fn.includes('applyThemeToWindows()'), '应调 applyThemeToWindows');
});
test('主窗口仍用 titleBarOverlay（不是换回有框窗口）', () => {
  assert(mainSrc.includes("titleBarStyle: 'hidden'"), '主窗口保持无框 + overlay');
  assert(mainSrc.includes('titleBarOverlay: { color: _themeBg'), '建窗口时仍按当前主题设 overlay');
});

console.log('\n[引导第 1 步 · 选主题]');
test('引导第 1 步有 6 个主题选项（纯黑/纯白/沙漠/绿洲/极客风/自动）', () => {
  assert(obHtml.includes('id="obThemeGrid"'), '应有 obThemeGrid');
  for (const t of ['black', 'white', 'desert', 'oasis', 'geek', 'auto']) {
    assert(obHtml.includes(`data-theme="${t}"`), `缺少主题选项 ${t}`);
  }
});
test('引导里点主题立即换（网页 + 保存），改动即保存', () => {
  const fn = obJs.slice(obJs.indexOf('#obThemeGrid'), obJs.indexOf('#obThemeGrid') + 1500);
  assert(fn.includes("api.setSettings({ theme: name })"), '点主题应保存 theme 设置');
  assert(fn.includes('document.documentElement.dataset.theme'), '点主题应立即换网页主题');
  assert(fn.includes('localStorage'), '应把解析后的主题写进 localStorage 防闪烁');
});
test('引导完成页汇总里有主题', () => {
  assert(obJs.includes('SUMMARY.theme'), '汇总应记主题');
  assert(obJs.includes('<b>主题：</b>'), '完成页应展示主题');
});
test('重看引导时回填已保存的主题（高亮正确选项）', () => {
  const fn = obJs.slice(obJs.indexOf('async function init()'), obJs.indexOf('async function init()') + 1500);
  assert(fn.includes('s.theme'), 'init 应读已保存的 theme');
  assert(fn.includes('#obThemeGrid'), 'init 应高亮对应的主题按钮');
});
test('引导主题区有样式（不裸奔）', () => {
  assert(obCss.includes('.ob-theme'), 'onboarding.css 应有 .ob-theme');
});

console.log('\n[设置 · 主题旁边的重启按钮]');
test('主题旁边有「重启应用」按钮', () => {
  assert(indexHtml.includes('id="btnRestartForTheme"'), '应有 btnRestartForTheme');
  const near = indexHtml.slice(indexHtml.indexOf('id="themeGrid"'), indexHtml.indexOf('id="themeGrid"') + 2500);
  assert(near.includes('btnRestartForTheme'), '按钮应在主题选择器旁边');
});
test('重启按钮点一下真的重启应用', () => {
  const fn = appSrc.slice(appSrc.indexOf('btnRestartForTheme'), appSrc.indexOf('btnRestartForTheme') + 500);
  assert(fn.includes('api.restartApp()'), '应调 api.restartApp');
});

console.log(`\n[theme-titlebar] ${passed} 通过，${failed} 失败${failed ? `：${failures.join('；')}` : ''}`);
process.exit(failed ? 1 : 0);
