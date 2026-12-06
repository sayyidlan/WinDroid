'use strict';
/**
 * WinDroid v3 新手引导 + 换皮回归测试（纯 Node，不需要 Electron）。
 *
 * 守住三件事：
 *   1. 首次启动进 4 步向导、完成记标记、老用户也拿到默认值；
 *   2. 用户可见的 ApkStart 字符串为 0（src/ui、src/i18n、src/locales）；
 *       （注意：这里查的是旧品牌 ApkStart，不是 WinDroid——v0.6.10 全量清扫时
 *       批量替换把这行的搜索串也改成了 WinDroid，导致测试反了，已改回。）
 *   3. 标题栏/空状态/兜底图标不再是绿三角与浅色渐变。
 *
 * 运行：node test/onboarding-test.js
 */
const assert = require('assert/strict');
const fs = require('fs');
const os = require('os');
const path = require('path');
const { execFileSync } = require('child_process');

let passed = 0;
let failed = 0;
function test(name, fn) {
  try { fn(); passed++; console.log(`  ✓ ${name}`); }
  catch (e) { failed++; console.error(`  ✗ ${name}\n    ${e.message}`); }
}

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

console.log('\n[新手引导 · 标记与接线]');

test('store 默认 onboardingDone=false', () => {
  const store = require('../src/core/store');
  assert.equal(store.DEFAULT_SETTINGS.onboardingDone, false);
});

test('老用户旧 settings.json 也能读到默认值（deepMerge）', () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'wd-ob-'));
  const dir = path.join(tmp, 'windroid');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'settings.json'),
    JSON.stringify({ uiLanguage: 'zh', engine: { prewarm: true } }));
  const out = execFileSync(process.execPath, ['-e',
    "console.log(JSON.stringify(require('/home/hatch/workspace/windroid-app/src/core/store').getSettings().onboardingDone))"],
    { env: { ...process.env, APPDATA: tmp }, encoding: 'utf8' });
  assert.equal(out.trim(), 'false', `老配置应补默认 false，实际 ${out.trim()}`);
  fs.rmSync(tmp, { recursive: true, force: true });
});

test('main.js：首次启动进向导、跳过 splash、完成切回主界面', () => {
  const main = read('src/main.js');
  assert.match(main, /needOnboarding = !store\.getSettings\(\)\.onboardingDone/);
  assert.match(main, /if \(!needOnboarding\) \{/);
  assert.match(main, /file: needOnboarding \? 'onboarding\.html' : 'index\.html'/);
  assert.match(main, /ipcMain\.handle\('onboarding:complete'/);
  assert.match(main, /onboardingDone: true/);
  assert.match(main, /loadFile\(path\.join\(__dirname, 'ui', page\)\)/);
});

test('向导文件齐全：4 步面板 + 关键按钮都在', () => {
  const html = read('src/ui/onboarding.html');
  for (const n of [1, 2, 3, 4]) assert.ok(html.includes(`data-panel="${n}"`), `缺第 ${n} 步`);
  for (const id of ['btnNext', 'btnBack', 'btnSkip', 'btnDownload', 'optPlay', 'optMagisk', 'optLauncher', 'btnPickRamdisk']) {
    assert.ok(html.includes(`id="${id}"`), `缺 #${id}`);
  }
  assert.ok(fs.existsSync(path.join(ROOT, 'src/ui/onboarding.js')));
  assert.ok(fs.existsSync(path.join(ROOT, 'src/ui/onboarding.css')));
  const js = read('src/ui/onboarding.js');
  assert.match(js, /autoDeploy\(\{ force: true \}\)/);
  assert.match(js, /provisionCheck\(\)/);
  assert.match(js, /provision:progress/);
  assert.match(js, /onboardingComplete\(\)/);
  assert.match(js, /googleEnv/); // v0.6.9: Play 开关现在存的是 Google 环境开关，不再是旧 compatImage
  assert.match(js, /magisk/);
});

test('preload 暴露 onboardingComplete', () => {
  assert.match(read('src/preload.js'), /onboardingComplete: \(\) => invoke\('onboarding:complete'\)/);
});

console.log('\n[换皮 · 用户可见字符串]');

test('src/ui + src/i18n + src/locales 里 0 个 ApkStart', () => {
  // 保留项（与 test/rebrand-sweep-test.js 的允许列表一致）：数据目录
  // %APPDATA%\apkstart 与共享目录 ApkStartShared 是不能改名的真实路径，
  // 改名会丢用户数据——手册/设置里写的是路径本身，不是品牌残留。
  const KEEP = [/%APPDATA%[\\/]apkstart/i, /ApkStartShared/];
  const hits = [];
  const walk = (dir) => {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.isDirectory()) { walk(p); continue; }
      const s = fs.readFileSync(p, 'utf8');
      s.split('\n').forEach((line, i) => {
        if (/apkstart/i.test(line) && !KEEP.some((re) => re.test(line))) {
          hits.push(`${path.relative(ROOT, p)}:${i + 1}`);
        }
      });
    }
  };
  for (const d of ['src/ui', 'src/i18n', 'src/locales']) walk(path.join(ROOT, d));
  assert.deepEqual(hits, [], `残留 ApkStart：${hits.join(', ')}`);
});

test('用户可见的旧更新源已改成 WinDroid（m0707）', () => {
  for (const loc of ['en', 'pt-BR', 'ru', 'zh-CN']) {
    const s = read(`src/locales/${loc}.json`);
    assert.ok(!s.includes('dee211-debug/windroid'), `${loc} 仍有 dee211-debug/windroid`);
    assert.ok(s.includes('dee211-debug/WinDroid'), `${loc} 缺 dee211-debug/WinDroid`);
  }
});

console.log('\n[换皮 · 图标与主题]');

test('兜底图标不再是绿三角：白 W + 绿点 + 扁平底', () => {
  const png = read('src/core/png.js');
  assert.ok(!png.includes('启动三角'), '仍有启动三角');
  assert.ok(!png.includes('#3ddc84') || png.includes('小圆点'), '绿三角色值应在小圆点处');
  assert.match(png, /WinDroid 图标/);
  const { drawAppIcon } = require('../src/core/png');
  const buf = drawAppIcon(32);
  assert.equal(buf.slice(1, 4).toString('ascii'), 'PNG');
});

test('标题栏品牌标不再是绿渐变播放键', () => {
  const html = read('src/ui/index.html');
  assert.ok(!html.includes('brandGrad'), '仍有绿渐变 brandGrad');
  assert.ok(!html.includes('#2ee6a6') && !html.includes('#12b886'), '仍有绿色值');
  assert.ok(html.includes('id="brandMark"'), '缺 brandMark');
  assert.ok(html.includes('#3ddc84'), '新标应保留一颗安卓绿小圆点');
  assert.ok(html.includes('assets/logo.png'), '空状态/标题栏应用新 logo');
});

test('空状态是一张卡片，不再是浅色插画', () => {
  const html = read('src/ui/index.html');
  assert.ok(!html.includes('empty-art'), '仍有旧浅色插画 empty-art');
  assert.ok(html.includes('empty-card'), '缺 empty-card');
  assert.ok(html.includes('class="empty-logo"'), '缺 empty-logo');
  assert.ok(html.includes('id="btnInstall2"'), '选择 APK 按钮丢失');
  assert.ok(html.includes('id="emptyHint"'), 'emptyHint 丢失');
});

test('theme.css：标题栏深色，无白渐变、无绿', () => {
  const css = read('src/ui/theme.css');
  assert.ok(!css.includes('rgba(255, 255, 255, .82)'), '仍有白渐变标题栏');
  assert.ok(!css.includes('15, 157, 99'), '仍有绿色值');
  assert.match(css, /\.titlebar \{\n  height: 46px;\n  flex: 0 0 46px;\n  background: var\(--bg\);/); // v0.6.9: 标题栏跟随主题 token，默认纯黑仍是 #010102
  assert.match(css, /\.empty-card \{/);
});

test('版本号已是 0.6.11', () => {
  const pkg = JSON.parse(read('package.json'));
  assert.equal(pkg.version, '0.6.11');
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
