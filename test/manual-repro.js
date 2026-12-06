'use strict';
// Repro: open manual.html exactly the way src/main.js openManual() does,
// then report what actually rendered.
const { app, BrowserWindow } = require('electron');
const path = require('path');

app.whenReady().then(async () => {
  const manualFile = path.join(__dirname, '..', 'src', 'ui', 'manual.html');
  const win = new BrowserWindow({
    width: 1080, height: 780, show: false,
    backgroundColor: '#010102', autoHideMenuBar: true,
    webPreferences: { nodeIntegration: false, contextIsolation: true, sandbox: false, spellcheck: false },
  });
  win.webContents.on('console-message', (_e, level, message, line, source) => {
    console.log('[renderer console]', level, message, `(${source}:${line})`);
  });
  win.webContents.on('did-fail-load', (_e, code, desc, url) => {
    console.log('[did-fail-load]', code, desc, url);
  });
  win.webContents.on('did-finish-load', () => console.log('[did-finish-load] url=', win.webContents.getURL()));
  const anchor = 'windroid-产品使用手册与问题解决方案';
  console.log('[loadFile] file=', manualFile, 'hash=', anchor);
  try {
    await win.loadFile(manualFile, { hash: anchor });
    console.log('[loadFile] resolved');
  } catch (e) {
    console.log('[loadFile] REJECTED:', e && e.message);
  }
  await new Promise((r) => setTimeout(r, 1500));
  const info = await win.webContents.executeJavaScript(`({
    url: location.href,
    title: document.title,
    bodyTextLen: (document.body ? document.body.innerText.length : -1),
    bodyBg: getComputedStyle(document.body).backgroundColor,
    scrollH: document.documentElement.scrollHeight,
    h1: (document.querySelector('h1') || {}).textContent || null,
    hash: location.hash,
    readyState: document.readyState
  })`);
  console.log('[dom]', JSON.stringify(info, null, 2));
  const img = await win.webContents.capturePage();
  // Sample pixels: center + a few points; report whether the page is (near-)black.
  const bmp = img.toBitmap();
  const { width, height } = img.getSize();
  const px = (x, y) => { const o = (y * width + x) * 4; return [bmp[o], bmp[o + 1], bmp[o + 2]]; };
  console.log('[pixels] size=', width, height,
    'center=', px(Math.floor(width / 2), Math.floor(height / 2)),
    'top-left=', px(60, 60), 'top-right=', px(width - 60, 60),
    'mid-left=', px(60, Math.floor(height / 2)));
  await img.toPNG();
  require('fs').writeFileSync('/tmp/manual-check/manual-shot.png', img.toPNG());
  console.log('[shot] saved /tmp/manual-check/manual-shot.png');
  app.quit();
});
app.on('window-all-closed', () => app.quit());
