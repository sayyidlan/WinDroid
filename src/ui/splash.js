'use strict';
const tr = (key, values) => window.i18n.t(key, values);
/* WinDroid 开机动画脚本：接收主进程的进度更新，控制淡出 */

const api = window.windroidSplash;
if (!api) { /* preload 未注入时静默退出 */ }

const $ = (id) => document.getElementById(id);

// 版本号
api?.version?.().then((v) => { if ($('ver')) $('ver').textContent = v || ''; }).catch(() => {});

// v0.6.9: 首次安装配置卡从启动画面里拿掉了——它之前和 logo/进度条挤在
// 480x360 的小窗口里，又重叠又被裁。首次配置现在是新手引导向导第 2 步
// 的整屏流程（带真实下载进度），启动画面只留 logo + 进度条 + 状态。

// 进度更新
api?.onProgress?.(async (p) => {
  await window.i18n.ready;
  if (!p) return;
  if (p.percent != null && $('progressBar')) {
    $('progressBar').style.width = Math.min(100, Math.max(0, p.percent)) + '%';
  }
  if (p.message && $('status')) {
    $('status').textContent = p.message;
  }
});

// 完成 → 淡出
api?.onDone?.(() => {
  const splash = $('splash');
  if (splash) {
    splash.classList.add('out');
    setTimeout(() => { api?.close?.(); }, 520);
  }
});
