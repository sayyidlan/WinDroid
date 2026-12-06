'use strict';
/* WinDroid v0.6.9: 主题 fast-path —— 必须在首绘前跑（放 <head> 里同步加载），
 * 否则每次打开都是先闪一下默认黑再跳到用户选的主题。
 * 之所以是独立文件而不是内联 <script>：页面的 CSP 是 script-src 'self'，
 * 内联脚本会被浏览器直接拒绝（控制台报错，主题也不生效）。 */
try { document.documentElement.dataset.theme = localStorage.getItem('windroid.theme') || 'black'; } catch (e) { /* ignore */ }
