'use strict';
/**
 * WinDroid v0.6.11 回归测试：ApkStart 全量清扫（纯 Node）。
 *
 * 用户原话是 "apkstart根本没改干净"。这次扫的是整个随包发出的部分
 * （src/ + package.json + engine/README.md），不是只扫 src/ui + src/locales。
 *
 * 规则：用户看得到的地方（界面文案、窗口标题、错误信息、日志、文档、
 * 安装脚本、更新器、文件关联）一处都不能留 "ApkStart" / "apkstart" /
 * "RoutineMiku"。只允许下面这些有明确理由的保留项，改名会弄坏已装用户：
 *   1. 数据目录 %APPDATA%\\apkstart（改名 = 设置/应用/存档全丢）；
 *   2. 商店版数据目录 %USERPROFILE%\\ApkStart（同上）；
 *   3. 共享目录 ApkStartShared（本机与安卓内，改名 = 用户文件被留在旧目录）；
 *   4. 文件关联 ProgID 'ApkStart.apk' 与注册表 STORE_KEY（改名 = 卸载时
 *      恢复不了用户原来的 .apk 关联）；
 *   5. 驱动格式串 'apkstart-driver/1'（严格校验，改名 = 用户已装驱动失效）；
 *   6. AVD 迁移代码里的旧名 LEGACY_AVD_NAME（就是用来认旧版的）；
 *   7. 旧变量名 APKSTART_* 只作为新变量 WINDROID_* 的兼容回退；
 *   8. leftovers.js 旧版本扫描要同时认 ApkStart* 与 WinDroid*（旧版目录
 *      本来就叫 ApkStart，不认就清不干净）；
 *   9. MIT 署名（package.json / electron-builder.yml / LICENSE 里
 *      "based on ApkStart by RoutineMiku" 是必须保留的上游署名）。
 *  10. v0.6.11 数据目录改名后的展示改写：displayPath() 的正则里必须写出
 *      旧名字才能把它换成 windroid（store.js 的三行 .replace），以及解释
 *      这件事的注释（store.js / main.js 里 "真实路径里还带着 apkstart"
 *      "用户永远看不到 apkstart" 等）——这些只在源码注释里，用户界面上
 *      永远只出现改写后的 windroid。
 *
 * 运行：node test/rebrand-sweep-test.js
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

// 保留项：每行一个正则，命中即允许（上面注释里逐条有理由）。
const ALLOWED = [
  /%APPDATA%[\\/]apkstart/i,                    // 1. 数据目录
  /%USERPROFILE%[\\/]ApkStart(?!Shared)/,       // 2. 商店版数据目录（不含 Shared）
  /ApkStartShared/,                             // 3. 共享目录
  /PROGID = 'ApkStart\.apk'/,                   // 4. ProgID
  /STORE_KEY = 'HKCU\\\\Software\\\\ApkStart'/, // 4. 关联备份注册表键
  /DRIVER_FORMAT = 'apkstart-driver\/1'/,       // 5. 驱动格式串
  /"format": "apkstart-driver\/1"/,             // 5. 示例驱动文件
  /'apkstart-driver\/1'/,                       // 5. 驱动格式串字面量（生成器 + 注释）
  /LEGACY_AVD_NAME = 'apkstart'/,               // 6. AVD 迁移旧名
  /apkstart\.avd/,                              // 6. 迁移代码/注释里的旧 AVD 名
  /apkstart\.ini/,                              // 6. 迁移代码里的旧 .ini
  /apkstart:5554/,                              // 6. 迁移注释里的旧窗口标题
  /process\.env\.APKSTART_/,                    // 7. 旧变量名兼容回退
  /'ApkStart', 'data'/,                         // 2. 商店版数据目录代码
  /'apkstart'\)/,                                // 1. 数据目录代码（store.js DATA_DIR）
  /apkstart 改名 windroid/,                      // 6. 迁移注释（AVD 从 apkstart 改名 windroid）
  /旧变量.*APKSTART_/,                           // 7. 兼容回退的注释（“兼容旧变量：APKSTART_…”）
  /基于 ApkStart/,                               // 9. MIT 署名（package.json 描述里的“基于 ApkStart”）
  /based on ApkStart by RoutineMiku/,           // 9. MIT 署名
  /\.replace\(.*apkstart.*windroid/i,            // 10. displayPath 改写正则（必须写出旧名才能换掉它）
  /用户永远看不到 apkstart/,                     // 10. 展示改写的解释注释
  /真实路径里还带着 apkstart/,                   // 10. 展示改写的解释注释
  /avdDir 里还带着 apkstart/,                    // 10. 展示改写的解释注释（AVD 目录版）
  /仍在用老目录（apkstart）/,                    // 10. 搬迁留守的解释注释
  /老目录名 apkstart → windroid/,                // 10. 展示改写的解释注释
];

function scanDir(dir, exts) {
  const out = [];
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) {
      if (e.name === 'node_modules') continue;
      out.push(...scanDir(p, exts));
    } else if (exts.includes(path.extname(e.name).toLowerCase())) {
      out.push(p);
    }
  }
  return out;
}

console.log('\n[随包文件：0 处用户可见的 ApkStart]');

test('src/ 里除保留项外没有 ApkStart / apkstart / RoutineMiku', () => {
  const files = scanDir(path.join(ROOT, 'src'), ['.js', '.html', '.css', '.json', '.ps1']);
  // leftovers.js 单独放行：它的旧版本扫描必须同时认两个名字（见文件内注释）。
  const bad = [];
  for (const f of files) {
    if (path.basename(f) === 'leftovers.js') continue;
    const lines = fs.readFileSync(f, 'utf8').split('\n');
    lines.forEach((line, i) => {
      if (/apkstart/i.test(line) && !/RoutineMiku/i.test(line)) {
        if (!ALLOWED.some((re) => re.test(line))) {
          bad.push(`${path.relative(ROOT, f)}:${i + 1}: ${line.trim().slice(0, 100)}`);
        }
      } else if (/RoutineMiku/i.test(line)) {
        if (!ALLOWED.some((re) => re.test(line))) {
          bad.push(`${path.relative(ROOT, f)}:${i + 1}: ${line.trim().slice(0, 100)}`);
        }
      }
    });
  }
  assert.equal(bad.length, 0, `还剩 ${bad.length} 处：\n${bad.slice(0, 10).join('\n')}`);
});

test('leftovers.js：旧版本扫描同时认 WinDroid* 与 ApkStart*', () => {
  const src = read('src/core/leftovers.js');
  assert.match(src, /\/\^\(WinDroid\|ApkStart\)\/i/);
  assert.match(src, /const EXES = \['WinDroid\.exe', 'ApkStart\.exe'\]/);
});

test('package.json 与 engine/README.md 里没有 ApkStart（署名行除外）', () => {
  for (const f of ['package.json', 'engine/README.md']) {
    const lines = read(f).split('\n');
    lines.forEach((line, i) => {
      if (/apkstart/i.test(line) && !ALLOWED.some((re) => re.test(line))) {
        assert.fail(`${f}:${i + 1}: ${line.trim().slice(0, 100)}`);
      }
    });
  }
});

console.log('\n[用户最先看到的那几个地方]');

test('模拟器窗口标题默认是 WinDroid，不再是 ApkStart', () => {
  const ps1 = read('src/core/win/agent.ps1');
  assert.match(ps1, /if \(t\.Length == 0\) t = "WinDroid";/);
  assert.ok(!/t = "ApkStart"/.test(ps1), '标题默认值还是 ApkStart');
});

test('priority.ps1 默认 AVD 是 windroid', () => {
  assert.match(read('src/core/win/priority.ps1'), /\[string\]\$Avd = 'windroid'/);
});

test('更新器就绪标记是 .windroid-ready', () => {
  const up = read('src/core/updater.js');
  assert.match(up, /_readyFile\(payload\) \{ return path\.join\(payload, '\.windroid-ready'\); \}/);
  assert.ok(!/\.apkstart-ready/.test(up), '更新器还在用 .apkstart-ready');
});

test('数据目录迁移提示里是 windroid.avd', () => {
  for (const locale of ['zh-CN', 'en', 'pt-BR', 'ru']) {
    const catalog = JSON.parse(read(`src/locales/${locale}.json`));
    assert.match(catalog.m0296, /windroid\.avd/);
    assert.ok(!/apkstart/i.test(catalog.m0296), `${locale} m0296 还在说 apkstart.avd`);
  }
});

test('环境变量已换成 WINDROID_*，旧名只作兼容回退', () => {
  const main = read('src/main.js');
  const olds = [...new Set([...main.matchAll(/process\.env\.(APKSTART_[A-Z_]+)/g)].map((m) => m[1]))].sort();
  assert.deepEqual(olds, ['APKSTART_HWACCEL', 'APKSTART_NO_SHELL_PROBE', 'APKSTART_WIN_H', 'APKSTART_WIN_W']);
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
