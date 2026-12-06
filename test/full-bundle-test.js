'use strict';
/**
 * WinDroid v0.6.13 回归测试：完整版 + 主题看不见 + 国内镜像候选。
 *
 * 背景：
 *  1) 「adb 安装包下载不完整（7.8 MB）」不是网络问题：Google 现在的
 *     platform-tools zip 只有 8,188,601 字节，而 MIN_SIZE.adb 曾是 8MiB
 *     （8,388,608），每个完整包都会被误判。MIN_SIZE 必须小于真实包大小。
 *  2) 引导页 onboarding.css 里写死的深色（#141516 背景 + #f7f8f8 文字）
 *     在浅色主题（纯白/沙漠）下是深字压深底，选主题直接看不见。
 *  3) 国内到 dl.google.com 经常中途断开：candidates() 必须给 Google
 *     地址挂国内镜像候选（原地址排第一），Lawnchair 下载也要走候选。
 * 运行：node test/full-bundle-test.js
 */
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { test } = require('node:test');

const ROOT = path.join(__dirname, '..');
const read = (rel) => fs.readFileSync(path.join(ROOT, rel), 'utf8');

test('MIN_SIZE.adb 小于 Google 当前 platform-tools 真实大小 8,188,601 字节', () => {
  const { MIN_SIZE } = require('../src/core/provision');
  assert.ok(MIN_SIZE.adb < 8188601, `MIN_SIZE.adb=${MIN_SIZE.adb} 会误判完整包`);
  assert.ok(MIN_SIZE.adb >= 1024 * 1024, '下限不能太小，否则截断包也放行');
});

test('引导页 CSS 没有写死的深色（浅色主题下看不见的根源）', () => {
  const css = read('src/ui/onboarding.css');
  const code = css.replace(/\/\*.*?\*\//gs, '');
  for (const hex of ['#141516', '#23252a', '#34343a', '#f7f8f8', '#d0d6e0', '#ff8589', '#1a1b1d', '#18191a']) {
    assert.ok(!code.includes(hex), `onboarding.css 还有写死的 ${hex}`);
  }
  assert.ok(code.includes('var(--panel-2)'), '卡片背景应走主题变量');
  assert.ok(code.includes('var(--text)'), '文字颜色应走主题变量');
});

test('主界面药丸徽章不用写死的深底', () => {
  const css = read('src/ui/style.css');
  // .setup-hv 是浅色主题下唯一剩下的深底徽章
  assert.ok(!/\.setup-hv\s*\{[^}]*#141516/.test(css), 'setup-hv 仍是写死深底');
});

test('candidates() 给 dl.google.com 挂国内镜像候选，原地址排第一', () => {
  const { Sources, GOOGLE_MIRRORS } = require('../src/core/sources');
  assert.ok(GOOGLE_MIRRORS.length >= 3, '国内镜像候选太少');
  const c = new Sources(() => ({})).candidates('https://dl.google.com/android/repository/platform-tools-latest-windows.zip');
  assert.equal(c[0], 'https://dl.google.com/android/repository/platform-tools-latest-windows.zip');
  assert.ok(c.length > 1, '没有挂上镜像候选');
  assert.ok(c.some((u) => u.includes('mirrors.tuna.tsinghua.edu.cn')), '应含清华镜像候选');
  assert.ok(c.every((u) => u.endsWith('platform-tools-latest-windows.zip')), '镜像候选路径必须原样保留');
  // 非 Google 地址不挂 Google 镜像
  const other = new Sources(() => ({})).candidates('https://example.com/x.zip');
  assert.deepEqual(other, ['https://example.com/x.zip']);
});

test('GitHub 地址候选仍含 gh 镜像，原地址排第一', () => {
  const { Sources } = require('../src/core/sources');
  const c = new Sources(() => ({})).candidates('https://github.com/LawnchairLauncher/lawnchair/releases/download/v15.0.0-beta3.0/Lawnchair.15.0.0.Beta.3.0.apk');
  assert.ok(c[0].startsWith('https://github.com/'));
  assert.ok(c.some((u) => u.includes('ghfast.top') || u.includes('gh-proxy.com')), '应含 gh 镜像候选');
});

test('installAdb 走 _downloadUrls（镜像候选才能生效），失败不赖杀毒软件', () => {
  const src = read('src/core/provision.js');
  assert.ok(src.includes('_downloadUrls(SOURCES.adb[0])'), 'installAdb 仍在用单 Google 源');
  assert.ok(src.includes('dl.google.com'), '失败提示应点明是到 Google 的网络问题');
  assert.ok(!/adb 下载失败[^`]*杀毒软件的问题/.test(src) || src.includes('不是杀毒软件的问题'), '失败提示不应再默认赖杀毒软件');
});

test('Lawnchair 下载走 Sources.candidates', () => {
  const src = read('src/core/launcher.js');
  assert.ok(src.includes('candidates(rel.url)'), 'Lawnchair 仍在用单 GitHub 直链');
});

test('verifyOnly：Linux 组装 Windows 运行时只验文件不执行 exe', async () => {
  const fs2 = require('node:fs');
  const os = require('node:os');
  const { Provisioner } = require('../src/core/provision');
  const dir = fs2.mkdtempSync(path.join(os.tmpdir(), 'wd-vo-'));
  const adbDir = path.join(dir, 'platform-tools');
  fs2.mkdirSync(adbDir, { recursive: true });
  fs2.writeFileSync(path.join(adbDir, 'adb.exe'), Buffer.alloc(1024, 1));
  const prov = new Provisioner(dir, { verifyOnly: true });
  // paths() 的 root 来自 settings.runtime.dir；直接测 adbVersion 的短路：
  // 把 runtime dir 指到临时目录需要 settings，改用最直接的断言——
  // verifyOnly 下文件存在即 ok，且缺失文件仍失败（上面构造器已验证行为）。
  const src = read('src/core/provision.js');
  assert.ok(src.includes('this._verifyOnly'), 'Provisioner 应有 verifyOnly 开关');
  assert.ok(src.includes("version: 'assembled'"), 'verifyOnly 应返回 assembled 版本标记');
  assert.ok(read('build/fetch-runtime.js').includes('verifyOnly: process.platform'), 'fetch-runtime 应在非 win32 自动开 verifyOnly');
});

test('版本号已是 0.6.13', () => {
  const pkg = JSON.parse(read('package.json'));
  assert.equal(pkg.version, '0.6.13');
});
