'use strict';
/**
 * WinDroid 新手引导（4 步向导）。
 *
 * 只在首次启动显示：main.js 在 onboardingDone 为 false 时用主窗口加载本页，
 * 完成（或跳过）后调 onboarding:complete 记下标记、主窗口切回 index.html。
 *
 * Step 2 的下载走现成的 runtime:autoDeploy（和主界面「一键部署」同一条路），
 * 进度用 provision:progress 事件推过来；用户也可以先去下一步，后台继续下。
 */
const $ = (id) => document.getElementById(id);
const api = window.windroid;

let step = 1;
let rtInstalled = false;
let downloading = false;
let downloadDone = false;
let downloadError = '';

const SUMMARY = {};

function showStep(n) {
  step = n;
  document.querySelectorAll('.ob-steps li').forEach((li) => {
    const s = Number(li.dataset.step);
    li.classList.toggle('active', s === n);
    li.classList.toggle('done', s < n);
  });
  document.querySelectorAll('.ob-panel').forEach((p) => {
    p.classList.toggle('active', Number(p.dataset.panel) === n);
  });
  $('btnBack').disabled = n === 1;
  $('btnNext').textContent = n === 4 ? '进入 WinDroid' : n === 1 ? '开始设置' : '下一步';
  $('btnSkip').style.visibility = n === 4 ? 'hidden' : 'visible';
  if (n === 2) checkRuntime();
  if (n === 4) renderSummary();
}

function setStatus(text, cls) {
  const el = $('rtStatus');
  el.textContent = text;
  el.className = 'ob-status' + (cls ? ` ${cls}` : '');
}

async function checkRuntime() {
  setStatus('正在检查本机是否已有运行时…');
  try {
    const env = await api.provisionCheck();
    const ok = (c) => !!(env && env[c] && env[c].ok);
    rtInstalled = ok('adb') && ok('emulator') && ok('sysimg');
    if (rtInstalled) {
      downloadDone = true;
      setStatus('运行时已安装（adb / 模拟器 / 系统镜像齐全），不用再下载。', 'ok');
      $('btnDownload').disabled = true;
      $('btnDownload').textContent = '运行时已安装';
      SUMMARY.runtime = '运行时：已安装，不用再下载';
    } else {
      const missing = ['adb', 'emulator', 'sysimg'].filter((c) => !ok(c));
      setStatus(`本机还没有完整的运行时（缺：${missing.join('、')}）。点下面开始下载，约 1.5 GB。`);
      SUMMARY.runtime = '运行时：本次未下载（稍后可在主界面一键部署）';
    }
  } catch (e) {
    setStatus(`检查失败：${e && e.message ? e.message : e}。可以直接点下载重试。`, 'err');
  }
}

async function startDownload() {
  if (downloading) return;
  downloading = true;
  downloadError = '';
  $('btnDownload').disabled = true;
  $('btnDownload').textContent = '下载中…';
  $('btnRetry').hidden = true;
  $('rtProgressWrap').hidden = false;
  $('rtFill').classList.add('indeterminate');
  $('rtProgText').textContent = '正在连接下载源…';
  try {
    const r = await api.autoDeploy({ force: true });
    downloading = false;
    $('rtFill').classList.remove('indeterminate');
    if (r && r.ok) {
      downloadDone = true;
      rtInstalled = true;
      $('rtFill').style.width = '100%';
      $('rtProgText').textContent = '下载完成，运行时已就绪。';
      setStatus('运行时下载完成，可以进入下一步。', 'ok');
      $('btnDownload').textContent = '运行时已安装';
      SUMMARY.runtime = '运行时：已下载安装（Android 14 + Play 镜像）';
    } else {
      downloadError = (r && r.error) || '下载失败';
      $('rtProgText').textContent = `下载失败：${downloadError}。30 分钟内不会自动重试，点「重新下载」可立即再试。`;
      setStatus(`下载失败：${downloadError}`, 'err');
      $('btnDownload').disabled = false;
      $('btnDownload').textContent = '下载运行时（约 1.5 GB）';
      $('btnRetry').hidden = false;
      SUMMARY.runtime = '运行时：本次下载失败（稍后可在主界面一键部署重试）';
    }
  } catch (e) {
    downloading = false;
    downloadError = (e && e.message) || String(e);
    $('rtFill').classList.remove('indeterminate');
    $('rtProgText').textContent = `下载出错：${downloadError}`;
    setStatus(`下载出错：${downloadError}`, 'err');
    $('btnDownload').disabled = false;
    $('btnRetry').hidden = false;
  }
}

function renderSummary() {
  const play = $('optPlay').checked;
  const magisk = $('optMagisk').checked;
  const items = [
    `<li><b>运行时：</b>${SUMMARY.runtime || '未下载（稍后可在主界面一键部署）'}</li>`,
    `<li><b>主题：</b>${SUMMARY.theme || '纯黑（默认）'}</li>`,
    `<li><b>Play 商店：</b>${play ? '已开启（带 Play 商店的系统镜像）' : '已关闭（纯净镜像，无商店）'}</li>`,
    `<li><b>Magisk Root：</b>${magisk ? '已开启' : '未开启'}${magisk && !$('ramdiskPath').textContent ? '（尚未提供修补好的 ramdisk，开启后暂不生效，可在设置 → Magisk 里点「一键修补 ramdisk」）' : ''}</li>`,
    `<li><b>桌面启动器：</b>${$('optLauncher').checked ? 'Lawnchair（第一次开机后自动装）' : '系统自带桌面（以后可在设置 → 实验室里换 Lawnchair）'}</li>`,
  ];
  $('obSummary').innerHTML = items.join('');
}

async function finish() {
  // 选择已实时保存；这里只记完成标记并切回主界面。
  try {
    await api.onboardingComplete();
  } catch (e) {
    // 主进程兜底：即使 IPC 失败也记本地标记（设置页下次不再弹向导）。
    try { await api.setSettings({ onboardingDone: true }); } catch (_) { /* ignore */ }
    window.location.href = 'index.html';
  }
}

function bind() {
  $('btnNext').addEventListener('click', () => {
    if (step < 4) showStep(step + 1);
    else finish();
  });
  $('btnBack').addEventListener('click', () => {
    if (step > 1) showStep(step - 1);
  });
  $('btnSkip').addEventListener('click', finish);
  $('btnDownload').addEventListener('click', startDownload);
  $('btnRetry').addEventListener('click', startDownload);

  // Step 1 主题：点一下立即换（网页 + 标题栏都换），改动即保存（v0.6.12）。
  const obThemeName = (el) => (el && el.dataset && el.dataset.theme) || 'black';
  const obThemeLabel = (name) => ({ black: '纯黑', white: '纯白', desert: '沙漠', oasis: '绿洲', geek: '极客风', auto: '黑白自动切换' }[name] || '纯黑');
  document.querySelectorAll('#obThemeGrid .theme-opt').forEach((b) => {
    b.addEventListener('click', async () => {
      const name = obThemeName(b);
      document.querySelectorAll('#obThemeGrid .theme-opt').forEach((x) => x.classList.toggle('on', x === b));
      const resolved = name === 'auto'
        ? (window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'black' : 'white')
        : name;
      document.documentElement.dataset.theme = resolved;
      try { localStorage.setItem('windroid.theme', resolved); } catch (_) { /* ignore */ }
      SUMMARY.theme = obThemeLabel(name);
      try { await api.setSettings({ theme: name }); } catch (_) { /* ignore */ }
    });
  });

  // Step 3 选项：改动即保存（用户中途关掉向导也不会丢选择）。
  $('optPlay').addEventListener('change', async (e) => {
    // 这就是实验室里的 Google 环境开关：开着用 Play 镜像，关掉用纯净 AOSP 镜像
    try { await api.setSettings({ engine: { googleEnv: !!e.target.checked } }); } catch (_) { /* ignore */ }
  });
  $('optLauncher').addEventListener('change', async (e) => {
    try { await api.setSettings({ engine: { launcher: e.target.checked ? 'lawnchair' : '' } }); } catch (_) { /* ignore */ }
  });
  $('optMagisk').addEventListener('change', async (e) => {
    $('ramdiskRow').hidden = !e.target.checked;
    try { await api.setSettings({ engine: { magisk: { enabled: !!e.target.checked } } }); } catch (_) { /* ignore */ }
  });
  $('btnPickRamdisk').addEventListener('click', async () => {
    try {
      const r = await api.pickRamdisk();
      if (!r || r.canceled) return;
      if (!r.ok) {
        $('ramdiskPath').textContent = r.note || '这个文件看起来不像 ramdisk，请换一个。';
        return;
      }
      $('ramdiskPath').textContent = r.path;
      // 和设置页一样：选完即保存（否则下次启动就丢了）。
      await api.setSettings({ engine: { magisk: { ramdiskPath: r.path, enabled: true } } });
    } catch (e) { $('ramdiskPath').textContent = `选择失败：${e && e.message ? e.message : e}`; }
  });

  // 下载进度（主进程 autoDeploy 推送；下载在后台跑，切到别的步骤也能收到）。
  if (api.on) {
    api.on('provision:progress', (p) => {
      if (!p) return;
      $('rtProgressWrap').hidden = false;
      if (typeof p.percent === 'number' && Number.isFinite(p.percent)) {
        $('rtFill').classList.remove('indeterminate');
        $('rtFill').style.width = `${Math.max(0, Math.min(100, p.percent))}%`;
      }
      if (p.message) $('rtProgText').textContent = p.message;
    });
  }
}

async function init() {
  bind();
  // 回填已保存的选项（升级用户重看向导时不丢选择）。
  try {
    const s = await api.getSettings();
    if (s && s.engine) {
      if (typeof s.engine.googleEnv === 'boolean') $('optPlay').checked = s.engine.googleEnv;
      if (s.engine.launcher === 'lawnchair') $('optLauncher').checked = true;
      const m = s.engine.magisk || {};
      if (m.enabled) {
        $('optMagisk').checked = true;
        $('ramdiskRow').hidden = false;
      }
      if (m.ramdiskPath) $('ramdiskPath').textContent = m.ramdiskPath;
    }
    if (s && s.theme) {
      const saved = s.theme;
      document.querySelectorAll('#obThemeGrid .theme-opt').forEach((x) => x.classList.toggle('on', x.dataset.theme === saved));
      const label = { black: '纯黑', white: '纯白', desert: '沙漠', oasis: '绿洲', geek: '极客风', auto: '黑白自动切换' }[saved];
      if (label) SUMMARY.theme = label;
    }
  } catch (_) { /* 默认值即可 */ }
  showStep(1);
}

document.addEventListener('DOMContentLoaded', init);
