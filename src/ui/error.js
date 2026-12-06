'use strict';
// 报错弹窗脚本：必须放在单独文件里——error.html 的 CSP 是 script-src 'self'，
// 内联 <script> 会被浏览器直接拦掉，弹窗永远是空的（v0.6.10 冒烟实测抓到）。
(function () {
  var api = window.windroid;
  var t = function (key, fallback) {
    try {
      var v = api && api.i18n && api.i18n.t(key);
      return (v && v !== key) ? v : fallback;
    } catch (_) { return fallback; }
  };
  // 当前这条报错的数据：render() 每次收到 error:show 就更新，
  // 「打开手册」按钮按它决定落到哪一节（黑屏 §6.15 / 安装失败 §6.2）。
  var current = null;
  function render(d) {
    if (!d) return;
    current = d;
    document.title = d.title || t('error.title', '安装失败');
    document.getElementById('errTitle').textContent = d.title || t('error.title', '安装失败');
    var codeEl = document.getElementById('errCode');
    if (d.code) { codeEl.hidden = false; codeEl.textContent = d.code; }
    else { codeEl.hidden = true; }
    // v0.6.11：黑屏类错误（action === 'switchGpu'）多一个「切换到软件渲染并重启」
    // 按钮，点了直接换渲染后端、重启运行时、重新打开当前应用；这时「我知道了」
    // 退成次要按钮，别两个蓝色主按钮并排抢注意力。其它错误不显示这个按钮。
    // 「打开手册」按钮也跟着走：黑屏落到手册 §6.15，安装失败还是 §6.2。
    var gpuBtn = document.getElementById('btnSwitchGpu');
    var closeBtn = document.getElementById('btnClose');
    var manualBtn = document.getElementById('btnManual');
    if (d.action === 'switchGpu') {
      gpuBtn.hidden = false;
      closeBtn.classList.remove('primary');
      closeBtn.classList.add('ghost');
      manualBtn.textContent = t('error.manual.render', '打开手册 §6.15 看更多');
    } else {
      gpuBtn.hidden = true;
      closeBtn.classList.remove('ghost');
      closeBtn.classList.add('primary');
      manualBtn.textContent = t('error.manual', '打开手册 §6.2 看更多');
    }
    // 认得的错误码：直接显示手册 §6.2 的大白话解释；不认得的：如实说没认出来，
    // 再给通用修法，不把原始报错原样丢给用户。
    document.getElementById('errMeaning').textContent = d.meaning
      || t('error.unknownMeaning', '没认出这个错误，只知道安装没装上。');
    document.getElementById('errWhy').textContent = d.why
      || t('error.unknownWhy', '原因有很多：包损坏、空间不够、签名不对、系统还没准备好，都可能。');
    var fixEl = document.getElementById('errFix');
    fixEl.innerHTML = '';
    var steps = (d.fix && d.fix.length ? d.fix : [
      t('error.genericFix1', '重启一次运行时，等状态条显示 Android 14 再装。'),
      t('error.genericFix2', '重新下载一个完整的 APK，放到纯英文路径再装。'),
      t('error.genericFix3', '还不行就把原始报错（下面那段）发给我们定位。'),
    ]);
    steps.forEach(function (s) {
      var li = document.createElement('li');
      li.textContent = s;
      fixEl.appendChild(li);
    });
    var raw = d.raw || '';
    document.getElementById('rawBox').hidden = !raw;
    document.getElementById('errRaw').textContent = raw;
  }
  document.getElementById('btnClose').addEventListener('click', function () {
    if (api && api.closeError) api.closeError().catch(function () { window.close(); });
    else window.close();
  });
  document.getElementById('btnSwitchGpu').addEventListener('click', function () {
    // v0.6.11：黑屏一键修复。主进程收到后换渲染后端、重启运行时、重开当前应用，
    // 报错窗由主进程关掉；这里不自己关，避免用户连点两次触发两次重启。
    if (api && api.switchGpu) api.switchGpu().catch(function () {});
  });
  document.getElementById('btnManual').addEventListener('click', function () {
    if (api && api.openManual) api.openManual({ topic: (current && current.manualTopic) || 'install', reason: 'error-dialog' }).catch(function () {});
  });
  document.getElementById('btnManual').textContent = t('error.manual', '打开手册 §6.2 看更多');
  document.getElementById('btnClose').textContent = t('error.dismiss', '我知道了');
  if (api && api.on) api.on('error:show', function (d) { render(d); });
})();
