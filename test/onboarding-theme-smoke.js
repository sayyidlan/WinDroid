'use strict';
/* 一次性冒烟：引导第 1 步主题选择（v0.6.12）。跑真实 Electron 渲染进程：
 * 6 个主题按钮都在、点「沙漠」立即换主题并保存、完成页汇总有主题。 */
const { app, BrowserWindow } = require('electron');
const fs = require('fs');
const path = require('path');

const ROOT = path.join(__dirname, '..');
const stub = path.join('/tmp', 'windroid-ob-smoke-preload.js');
fs.writeFileSync(stub, `
const { contextBridge } = require('electron');
const calls = [];
contextBridge.exposeInMainWorld('windroid', {
  getSettings: async () => ({ theme: 'black', engine: {} }),
  setSettings: async (p) => { calls.push(p); globalThis.__calls = calls; return {}; },
  provisionCheck: async () => ({}),
  autoDeploy: async () => ({ ok: true }),
  pickRamdisk: async () => ({ canceled: true }),
  on: () => {},
  _calls: calls,
});
`);
app.whenReady().then(async () => {
  const win = new BrowserWindow({
    width: 1000, height: 800, show: false,
    webPreferences: { preload: stub, contextIsolation: true, nodeIntegration: false, sandbox: false },
  });
  await win.loadFile(path.join(ROOT, 'src', 'ui', 'onboarding.html'));
  await new Promise((r) => setTimeout(r, 800));
  const res = await win.webContents.executeJavaScript(`(async () => {
    const btns = [...document.querySelectorAll('#obThemeGrid .theme-opt')];
    const themes = btns.map(b => b.dataset.theme);
    const desert = btns.find(b => b.dataset.theme === 'desert');
    desert.click();
    await new Promise(r => setTimeout(r, 300));
    const saved = window.windroid._calls;
    // 跳到第 4 步看汇总
    document.querySelectorAll('.ob-panel').forEach(p => p.classList.remove('active'));
    document.querySelector('[data-panel="4"]').classList.add('active');
    return {
      themes, count: btns.length,
      themeAfterClick: document.documentElement.dataset.theme,
      desertOn: desert.classList.contains('on'),
      saved: saved.map(s => JSON.stringify(s)),
      summaryHasTheme: document.getElementById('obSummary').textContent.includes('主题'),
      summaryText: document.getElementById('obSummary').textContent.slice(0, 200),
    };
  })()`);
  console.log(JSON.stringify(res, null, 2));
  await win.webContents.capturePage().then((img) => {
    fs.mkdirSync(path.join(ROOT, 'test', 'out'), { recursive: true });
    fs.writeFileSync(path.join(ROOT, 'test', 'out', 'onboarding-theme.png'), img.toPNG());
  });
  const ok = res.count === 6 && res.themeAfterClick === 'desert' && res.desertOn
    && res.saved.some((s) => s.includes('"theme":"desert"'));
  console.log(ok ? 'ONBOARDING-THEME-SMOKE OK' : 'ONBOARDING-THEME-SMOKE FAIL');
  app.exit(ok ? 0 : 1);
});
