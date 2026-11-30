// Generates Leantune's icon set with no dependencies (Node built-ins only):
//   node src-tauri/icons/gen-icons.mjs
// The logo is an "L" with two rising bars (an equalizer: lean + tune) on a
// teal rounded square. logo.svg holds the same geometry for `pnpm tauri icon`.
import { writeFileSync } from "node:fs";
import { deflateSync } from "node:zlib";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const OUT = dirname(fileURLToPath(import.meta.url));

// Geometry in unit coordinates: [x0, y0, x1, y1, cornerRadius].
const BG = [0.03, 0.03, 0.97, 0.97, 0.22];
const GLYPH = [
  [0.26, 0.22, 0.38, 0.78, 0.06], // L stem
  [0.26, 0.66, 0.74, 0.78, 0.06], // L foot
  [0.47, 0.44, 0.57, 0.58, 0.05], // short bar
  [0.64, 0.3, 0.74, 0.58, 0.05], // tall bar
];
const TOP = [45, 212, 191]; // #2dd4bf
const BOTTOM = [15, 95, 115]; // #0f5f73

function roundRectSdf(px, py, [x0, y0, x1, y1, r]) {
  const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2;
  const bx = (x1 - x0) / 2 - r, by = (y1 - y0) / 2 - r;
  const qx = Math.abs(px - cx) - bx, qy = Math.abs(py - cy) - by;
  const outside = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
  return outside + Math.min(Math.max(qx, qy), 0) - r;
}

function render(size) {
  const SS = 4; // 4x4 supersampling
  const rgba = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let bg = 0, fg = 0;
      for (let sy = 0; sy < SS; sy++) {
        for (let sx = 0; sx < SS; sx++) {
          const px = (x + (sx + 0.5) / SS) / size;
          const py = (y + (sy + 0.5) / SS) / size;
          if (roundRectSdf(px, py, BG) <= 0) {
            bg++;
            if (GLYPH.some((g) => roundRectSdf(px, py, g) <= 0)) fg++;
          }
        }
      }
      const n = SS * SS;
      const a = bg / n;
      const f = bg ? fg / bg : 0;
      const t = (x + y) / (2 * size); // diagonal gradient
      const i = (y * size + x) * 4;
      for (let c = 0; c < 3; c++) {
        const base = TOP[c] + (BOTTOM[c] - TOP[c]) * t;
        rgba[i + c] = Math.round(base + (255 - base) * f);
      }
      rgba[i + 3] = Math.round(a * 255);
    }
  }
  return rgba;
}

const CRC_TABLE = Array.from({ length: 256 }, (_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC_TABLE[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, "ascii"), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
function png(size) {
  const rgba = render(size);
  const raw = Buffer.alloc(size * (size * 4 + 1));
  for (let y = 0; y < size; y++) {
    raw[y * (size * 4 + 1)] = 0; // filter: none
    rgba.copy(raw, y * (size * 4 + 1) + 1, y * size * 4, (y + 1) * size * 4);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// 32-bit BMP (DIB) entry for an .ico: bottom-up BGRA plus an empty AND mask.
function dib(size) {
  const rgba = render(size);
  const maskRow = Math.ceil(size / 32) * 4;
  const header = Buffer.alloc(40);
  header.writeUInt32LE(40, 0);
  header.writeInt32LE(size, 4);
  header.writeInt32LE(size * 2, 8);
  header.writeUInt16LE(1, 12);
  header.writeUInt16LE(32, 14);
  header.writeUInt32LE(size * size * 4 + maskRow * size, 20);
  const pixels = Buffer.alloc(size * size * 4);
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      const s = (y * size + x) * 4;
      const d = ((size - 1 - y) * size + x) * 4;
      pixels[d] = rgba[s + 2];
      pixels[d + 1] = rgba[s + 1];
      pixels[d + 2] = rgba[s];
      pixels[d + 3] = rgba[s + 3];
    }
  }
  return Buffer.concat([header, pixels, Buffer.alloc(maskRow * size)]);
}

function ico(sizes) {
  const images = sizes.map((s) => (s >= 256 ? png(s) : dib(s)));
  const head = Buffer.alloc(6);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(sizes.length, 4);
  const entries = [];
  let offset = 6 + 16 * sizes.length;
  sizes.forEach((s, i) => {
    const e = Buffer.alloc(16);
    e[0] = s >= 256 ? 0 : s;
    e[1] = s >= 256 ? 0 : s;
    e.writeUInt16LE(1, 4); // planes
    e.writeUInt16LE(32, 6); // bpp
    e.writeUInt32LE(images[i].length, 8);
    e.writeUInt32LE(offset, 12);
    offset += images[i].length;
    entries.push(e);
  });
  return Buffer.concat([head, ...entries, ...images]);
}

function svg() {
  const k = 1024;
  const rect = ([x0, y0, x1, y1, r], fill) =>
    `<rect x="${x0 * k}" y="${y0 * k}" width="${(x1 - x0) * k}" height="${(y1 - y0) * k}" rx="${r * k}" fill="${fill}"/>`;
  const hex = (c) => "#" + c.map((v) => v.toString(16).padStart(2, "0")).join("");
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${k} ${k}">
  <defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${hex(TOP)}"/><stop offset="1" stop-color="${hex(BOTTOM)}"/></linearGradient></defs>
  ${rect(BG, "url(#g)")}
  ${GLYPH.map((g) => rect(g, "#ffffff")).join("\n  ")}
</svg>
`;
}

writeFileSync(join(OUT, "32x32.png"), png(32));
writeFileSync(join(OUT, "128x128.png"), png(128));
writeFileSync(join(OUT, "128x128@2x.png"), png(256));
writeFileSync(join(OUT, "icon.png"), png(512));
writeFileSync(join(OUT, "icon.ico"), ico([16, 24, 32, 48, 64, 256]));
writeFileSync(join(OUT, "logo.svg"), svg());
console.log("icons written to", OUT);
