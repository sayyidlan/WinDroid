'use strict';
/**
 * WinDroid v0.6.11 回归测试：应用窗口一直黑屏（纯 Node，不需要 Electron）。
 *
 * 守住四件事（v0.6.10 的微信黑屏录像暴露的）：
 *   1. 渲染探针是真的像素检查：纯黑帧判黑、有文字/图标的深色帧不判黑、
 *      损坏的截屏不判黑（探针失败 ≠ 黑屏）；
 *   2. 开机/启动应用时黑屏真的会降级换渲染后端（host → angle_indirect →
 *      swangle），而不是只记一条日志；降级启动不再关快照
 *      （只跳过加载旧快照），「Snapshots have been disabled」不应再出现；
 *   3. 应用窗口不再重复开：分离附加（detached）走同一份 in-flight
 *      承诺，壳窗口晚到的 ready-to-show 不再把黑壳顶回已附着的模拟器
 *      窗口上面，分离模式下壳窗口的缩放不再藏模拟器窗口；
 *   4. 黑屏走报错弹窗：弹窗里直接给原因和一键修复
 *      （切换到软件渲染并重启），而不是静悄悄留一个黑窗口。
 *
 * 运行：node test/render-black-test.js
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
const { analyzeFrame } = require('../src/core/adb');
const { planVariants, gpuCandidates } = require('../src/core/doctor');
const { describeAppError } = require('../src/core/install-errors');

function rawFrame(w, h, fill) {
  const buf = Buffer.alloc(12 + w * h * 4);
  buf.writeUInt32LE(w, 0);
  buf.writeUInt32LE(h, 4);
  buf.writeUInt32LE(1, 8); // RGBA_8888
  for (let i = 12; i < buf.length; i += 4) {
    const px = typeof fill === 'function' ? fill((i - 12) / 4) : fill;
    buf[i] = px[0]; buf[i + 1] = px[1]; buf[i + 2] = px[2]; buf[i + 3] = 255;
  }
  return buf;
}

console.log('\n[黑屏 · 渲染探针 analyzeFrame]');

test('全黑帧判黑', () => {
  const a = analyzeFrame(rawFrame(64, 36, [0, 0, 0]));
  assert(a && a.black === true, '纯黑帧应判 black');
  assert(a.mean < 48 && a.nearBlackFrac > 0.9, '纯黑帧均值与全黑占比应达标');
});

test('深色但有文字/图标的帧不判黑', () => {
  // 黑底 + 白色文字块：微信启动页/深色应用的典型画面，标准差大，不能误判。
  const a = analyzeFrame(rawFrame(64, 36, (i) => {
    const x = i % 64, y = Math.floor(i / 64);
    return (x > 20 && x < 44 && y > 12 && y < 24) ? [255, 255, 255] : [8, 8, 8];
  }));
  assert(a && a.black === false, '有白块的深色帧不应判 black');
});

test('亮色帧不判黑', () => {
  const a = analyzeFrame(rawFrame(64, 36, [240, 240, 240]));
  assert(a && a.black === false, '亮帧不应判 black');
});

test('损坏/过短的截屏返回 null，不判黑', () => {
  assert(analyzeFrame(Buffer.alloc(0)) === null, '空缓冲应返回 null');
  assert(analyzeFrame(Buffer.alloc(11)) === null, '不足 12 字节头应返回 null');
  assert(analyzeFrame(Buffer.from('not a screencap at all')) === null, '垃圾数据应返回 null');
});

test('非 RGBA_8888 格式返回 null', () => {
  const buf = rawFrame(64, 36, [0, 0, 0]);
  buf.writeUInt32LE(2, 8); // format 2 = RGB_565，解析器不支持
  assert(analyzeFrame(buf) === null, '未知格式应返回 null 而不是误判');
});

console.log('\n[黑屏 · GPU 降级与快照]');

test('现代模拟器的 GPU 候选含 angle_indirect，且排在 host 之后、swangle 之前', () => {
  const list = gpuCandidates('37.0.0');
  assert(list[0] === 'host', '首选仍是 host');
  assert(list.includes('angle_indirect'), '候选应含 angle_indirect（ANGLE/D3D，仍走显卡）');
  assert(list.indexOf('angle_indirect') < list.indexOf('swangle'), 'angle_indirect 应优先于纯 CPU 的 swangle');
});

test('降级方案里不再有关快照的变体', () => {
  const variants = planVariants({ emulatorVersion: '36.2.0', gpuMode: 'auto', accel: true });
  assert(variants.length >= 2, '应至少有两个降级变体');
  for (const v of variants) {
    assert(v.snapshot !== false, `${v.label} 不应再用 snapshot:false（会弹 Snapshots have been disabled）`);
  }
  const noLoad = variants.filter((v) => v.snapshotLoad === false);
  assert(noLoad.length >= 1, '降级变体应有跳过加载旧快照的（snapshotLoad:false），而不是关快照');
});

test('开机黑屏会换渲染后端重试，而不是记日志了事', () => {
  const src = read('src/core/emulator.js');
  assert(/renderHealth\(\{\s*tries: 5/.test(src), '开机后应调用 renderHealth 验帧');
  assert(/lastDiagnosis = \{\s*code: 'RENDER_BLACK'/.test(src), '黑屏应记 RENDER_BLACK 诊断');
  assert(/_noteGpuFailure\(plan\)/.test(src), '黑屏应把当前后端记为坏后端，下次开机降级');
  assert(/await this\.killAttempt\(\)/.test(src), '黑屏后应杀掉当前尝试再换后端');
});

test('模拟器参数：-no-snapshot 只在用户真关快照时出现', () => {
  const src = read('src/core/emulator.js');
  // 跳过加载旧快照用 -no-snapshot-load；彻底关快照只认用户显式关（keepSnapshot === false）
  // 或历史遗留的 snapshot === false 参数（现在没有任何降级方案再传它）。
  assert(src.includes("args.push('-no-snapshot-load')"), '应有 -no-snapshot-load（跳过加载，退出照常保存）');
  const needle = "args.push('-no-snapshot')";
  let idx = src.indexOf(needle);
  let count = 0;
  while (idx !== -1) {
    count++;
    const ctx = src.slice(Math.max(0, idx - 600), idx);
    assert(/!wantSnapshot/.test(ctx) || /snapshot !== false/.test(ctx),
      '-no-snapshot 只应在用户关快照（!wantSnapshot）或 snapshot === false 分支出现');
    idx = src.indexOf(needle, idx + needle.length);
  }
  assert(count === 2, `应恰好两处 -no-snapshot（用户关 / 历史分支），实际 ${count} 处`);
});

console.log('\n[黑屏 · 窗口不重复、不闪]');

test('分离附加串行化：并发调用共用同一份 in-flight 承诺', () => {
  const src = read('src/core/appwin.js');
  assert(/this\._detachPromise = null/.test(src), '应有 _detachPromise 串行化字段');
  assert(/if \(this\._detachPromise\) return this\._detachPromise/.test(src), '并发 openDetached 应返回同一承诺');
  assert(/_openDetachedInner\(\)/.test(src), '真正的工作应在 _openDetachedInner 里');
});

test('壳窗口晚到的 ready-to-show 不再把黑壳顶回模拟器窗口上面', () => {
  const src = read('src/core/appwin.js');
  assert(/detachedMode && this\._detachedShown/.test(src), '应有 detachedShown 守卫');
  assert(src.includes('return;') && /ready-to-show/.test(src), 'ready-to-show 应有早退分支');
});

test('分离模式下壳窗口缩放/嵌入不再藏模拟器窗口', () => {
  const src = read('src/core/appwin.js');
  assert(/fitNow\(\)[\s\S]{0,300}detachedMode && this\._detachedShown/.test(src) || /if \(this\.detachedMode && this\._detachedShown\) return;/.test(src),
    'fitNow 在分离已显示时应直接返回，不调 agent.fit');
  assert(/embed\(\)[\s\S]{0,400}already-detached/.test(src), '已分离显示时 embed 应拒绝，不再 SetParent 进隐藏的壳');
});

test('等待中先藏模拟器窗口再亮壳，不再两窗并排', () => {
  const src = read('src/core/appwin.js');
  assert(/showWaiting[\s\S]{0,600}agent\.hide\(\)/.test(src), 'showWaiting 应先藏模拟器窗口');
});

console.log('\n[黑屏 · 报错弹窗与一键修复]');

test('RENDER_BLACK 映射到带一键修复的弹窗', () => {
  const e = describeAppError('RENDER_BLACK');
  assert(e && e.code === 'RENDER_BLACK', '应映射到 RENDER_BLACK');
  assert(e.action === 'switchGpu', '应带 switchGpu 一键修复动作');
  assert(e.manualTopic === 'render', '手册按钮应落到 render（§6.15），不是 install');
  assert(typeof e.meaning === 'string' && e.meaning.length > 0, '应有大白话含义');
  assert(Array.isArray(e.fix) && e.fix.length >= 2, '应有至少两步具体做法');
});

test('弹窗有「切换到软件渲染并重启」按钮，默认隐藏', () => {
  const html = read('src/ui/error.html');
  assert(html.includes('id="btnSwitchGpu"'), 'error.html 应有 btnSwitchGpu');
  assert(/id="btnSwitchGpu"[^>]*hidden/.test(html), '按钮默认应隐藏，只在黑屏类错误时出现');
  const js = read('src/ui/error.js');
  assert(/d\.action === 'switchGpu'/.test(js), 'error.js 应按 action 显示切换按钮');
  assert(/api\.switchGpu\(\)/.test(js), 'error.js 应调 api.switchGpu');
});

test('preload 暴露 switchGpu，主进程处理后重启运行时并重开应用', () => {
  const preload = read('src/preload.js');
  assert(/switchGpu/.test(preload), 'preload 应暴露 switchGpu');
  const main = read('src/main.js');
  const start = main.indexOf("ipcMain.handle('error:switchGpu'");
  assert(start !== -1, '主进程应处理 error:switchGpu');
  const handler = main.slice(start, main.indexOf('ipcMain.handle', start + 10));
  assert(/gpuMode: 'swangle'/.test(handler), '一键修复应把渲染后端切到 swangle');
  assert(/runtime\.ensure\(\{/.test(handler), '切后端后应重启运行时');
  assert(/runLaunch\(pkg\)/.test(handler), '重启后应重新打开当前应用');
});

test('启动应用时黑屏真的弹报错窗，而不是只记日志', () => {
  const main = read('src/main.js');
  assert(/renderHealth\(\{\s*tries: 4/.test(main), '启动应用后应验帧');
  assert(/renderBlackShown/.test(main), '每轮启动只弹一次黑屏窗');
  assert(/showErrorDialog\(\{[\s\S]{0,200}RENDER_BLACK/.test(main), '黑屏应调 showErrorDialog 且带 RENDER_BLACK');
  assert(!/title: '应用打开了，但是黑屏'/.test(main), '标题不应再是写死在主进程的中文，应走 i18n 键');
});

console.log(`\n结果：${passed} 通过，${failed} 失败\n`);
process.exit(failed ? 1 : 0);
