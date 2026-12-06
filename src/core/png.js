'use strict';
/**
 * 零依赖 PNG 编码器 + 程序图标绘制
 * 这样不必往仓库里塞二进制素材，也便于换主题色时动态重绘。
 */
const zlib = require('zlib');

const CRC_TABLE = (() => {
  const t = new Int32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c;
  }
  return t;
})();

function crc32(buf) {
  let c = -1;
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  return (c ^ -1) >>> 0;
}

function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body), 0);
  return Buffer.concat([len, body, crc]);
}

/** RGBA 像素（Uint8Array，长度 w*h*4）→ PNG Buffer */
function encodePng(width, height, rgba) {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;   // bit depth
  ihdr[9] = 6;   // RGBA
  ihdr[10] = 0; ihdr[11] = 0; ihdr[12] = 0;

  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[y * (stride + 1)] = 0;
    Buffer.from(rgba.buffer, rgba.byteOffset + y * stride, stride)
      .copy(raw, y * (stride + 1) + 1);
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// ---------------- 极简绘制（4x 超采样抗锯齿） ----------------

function roundRectAlpha(x, y, w, h, r, px, py) {
  const cx = Math.min(Math.max(px, x + r), x + w - r);
  const cy = Math.min(Math.max(py, y + r), y + h - r);
  const dx = px - cx;
  const dy = py - cy;
  return dx * dx + dy * dy <= r * r ? 1 : 0;
}

function pointInTriangle(px, py, ax, ay, bx, by, cx, cy) {
  const d1 = (px - bx) * (ay - by) - (ax - bx) * (py - by);
  const d2 = (px - cx) * (by - cy) - (bx - cx) * (py - cy);
  const d3 = (px - ax) * (cy - ay) - (cx - ax) * (py - ay);
  const neg = d1 < 0 || d2 < 0 || d3 < 0;
  const pos = d1 > 0 || d2 > 0 || d3 > 0;
  return !(neg && pos);
}

/**
 * 绘制 WinDroid 图标：扁平深色圆角方块 + 白色 W + 右上角一颗安卓绿小圆点。
 * 与新 logo（assets/logo.png）同一造型；旧版的绿色播放三角已不用。
 * 用在：窗口/托盘图标回退（logo.png 缺失时）、桌面快捷方式的兜底图标。
 * @param {number} size 输出边长
 */
function drawAppIcon(size = 256) {
  const SS = 4;
  const S = size * SS;
  const acc = new Float32Array(size * size * 4); // 累积

  const pad = S * 0.06;
  const box = { x: pad, y: pad, w: S - pad * 2, h: S - pad * 2, r: S * 0.24 };

  // W：四段等宽笔画（A→B→C→D→E），每段画成一个四边形
  const W = [[0.28, 0.30], [0.41, 0.70], [0.50, 0.38], [0.59, 0.70], [0.72, 0.30]];
  const HALF = 0.045; // 笔画半宽（单位坐标）
  const quads = [];
  for (let i = 0; i < W.length - 1; i++) {
    const [x1, y1] = W[i];
    const [x2, y2] = W[i + 1];
    const dx = x2 - x1;
    const dy = y2 - y1;
    const len = Math.hypot(dx, dy);
    const nx = (-dy / len) * HALF;
    const ny = (dx / len) * HALF;
    quads.push([
      [x1 + nx, y1 + ny], [x2 + nx, y2 + ny],
      [x2 - nx, y2 - ny], [x1 - nx, y1 - ny],
    ]);
  }
  // 安卓绿小圆点（右上角）
  const DOT = { x: 0.735, y: 0.235, r: 0.032 };

  const inQuad = (px, py, q) => pointInTriangle(px, py, q[0][0], q[0][1], q[1][0], q[1][1], q[2][0], q[2][1])
    || pointInTriangle(px, py, q[0][0], q[0][1], q[2][0], q[2][1], q[3][0], q[3][1]);

  for (let y = 0; y < S; y++) {
    for (let x = 0; x < S; x++) {
      const px = (x + 0.5) / S;
      const py = (y + 0.5) / S;
      if (!roundRectAlpha(box.x, box.y, box.w, box.h, box.r, x + 0.5, y + 0.5)) continue;

      let r = 15; let g = 16; let b = 17; // #0f1011 扁平底色
      let inW = false;
      for (const q of quads) {
        if (inQuad(px, py, q)) { inW = true; break; }
      }
      if (inW) { r = 247; g = 248; b = 248; } // 白色 W
      const ddx = px - DOT.x;
      const ddy = py - DOT.y;
      if (ddx * ddx + ddy * ddy <= DOT.r * DOT.r) { r = 61; g = 220; b = 132; } // #3ddc84 小圆点

      const oy = Math.floor(y / SS);
      const ox = Math.floor(x / SS);
      const idx = (oy * size + ox) * 4;
      acc[idx] += r; acc[idx + 1] += g; acc[idx + 2] += b; acc[idx + 3] += 255;
    }
  }

  const out = new Uint8Array(size * size * 4);
  const n = SS * SS;
  for (let i = 0; i < size * size; i++) {
    out[i * 4] = Math.round(acc[i * 4] / n);
    out[i * 4 + 1] = Math.round(acc[i * 4 + 1] / n);
    out[i * 4 + 2] = Math.round(acc[i * 4 + 2] / n);
    out[i * 4 + 3] = Math.round(acc[i * 4 + 3] / n);
  }
  return encodePng(size, size, out);
}

module.exports = { encodePng, drawAppIcon };
