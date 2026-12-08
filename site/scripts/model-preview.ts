/**
 * Renders the glyph-dither models (src/lib/glyph3d.ts) side by side into 1 PNG, as the site draws
 * them: ember glyphs on the graph's dark box. 0 dependency: Node strips the types, zlib packs the PNG.
 *
 *   node site/scripts/model-preview.ts [model…] [--time=1] > models.png
 *
 * 0 model: all of them.
 */

import { deflateSync } from 'node:zlib';
import { CELLS, MODELS, renderModel } from '../src/lib/glyph3d.ts';

/** Px per glyph unit: a cell spans 6 units, the glyph 5 of them. */
const SCALE = 2;
const CELL = 6 * SCALE;
const BACKGROUND = [15, 5, 2];
const EMBER = [204, 92, 16];

const args = process.argv.slice(2);
const time = Number(args.find((arg) => arg.startsWith('--time='))?.slice(7) ?? 1);
const names = args.filter((arg) => !arg.startsWith('--'));
const models = names.length ? names : Object.keys(MODELS);
const unknown = models.filter((name) => !MODELS[name]);

if (unknown.length) {
  process.stderr.write(`unknown model: ${unknown.join(', ')}. models: ${Object.keys(MODELS).join(', ')}\n`);
  process.exit(1);
}

const side = CELLS * CELL;
const [width, height] = [side * models.length, side];
const pixels = Buffer.alloc(width * height * 3);

for (let at = 0; at < width * height; at++) pixels.set(BACKGROUND, at * 3);

/** Blends EMBER at ALPHA over a rect in glyph units, from the cell's top left (LEFT, TOP) in px. */
function rect(left: number, top: number, x: number, y: number, w: number, h: number, alpha: number): void {
  for (let row = top + y * SCALE; row < top + (y + h) * SCALE; row++) {
    for (let col = left + x * SCALE; col < left + (x + w) * SCALE; col++) {
      const at = (row * width + col) * 3;

      EMBER.forEach((ember, channel) => (pixels[at + channel] = Math.round(pixels[at + channel]! * (1 - alpha) + ember * alpha)));
    }
  }
}

/** The glyphs as machines.ts's drawGlyph draws them. */
function glyph(left: number, top: number, code: number, alpha: number): void {
  const parts: Record<number, number[][]> = {
    5: [[0, 0, 5, 5]],
    4: [[0, 0, 5, 1], [0, 4, 5, 1], [0, 1, 1, 3], [4, 1, 1, 3]],
    3: [[0, 1, 5, 1], [0, 3, 5, 1]],
    2: [[2, 1, 1, 1], [2, 3, 1, 1]],
    1: [[2, 2, 1, 1]],
  };

  for (const [x, y, w, h] of parts[code] ?? []) rect(left, top, x!, y!, w!, h!, alpha);
}

models.forEach((name, slot) => {
  renderModel(name, time, slot * 1.3).forEach(([code, alpha], index) => {
    if (code) glyph(slot * side + (index % CELLS) * CELL, Math.floor(index / CELLS) * CELL, code, alpha);
  });
});

function chunk(type: string, data: Buffer): Buffer {
  const head = Buffer.alloc(8);
  const tail = Buffer.alloc(4);

  head.writeUInt32BE(data.length);
  head.write(type, 4, 'ascii');
  tail.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), data])));

  return Buffer.concat([head, data, tail]);
}

function crc32(bytes: Buffer): number {
  let crc = ~0;

  for (const byte of bytes) {
    crc ^= byte;
    for (let bit = 0; bit < 8; bit++) crc = (crc >>> 1) ^ (0xedb88320 & -(crc & 1));
  }

  return ~crc >>> 0;
}

const header = Buffer.alloc(13);
const rows = Buffer.alloc((width * 3 + 1) * height);

header.writeUInt32BE(width);
header.writeUInt32BE(height, 4);
header.set([8, 2, 0, 0, 0], 8);
for (let row = 0; row < height; row++) pixels.copy(rows, row * (width * 3 + 1) + 1, row * width * 3, (row + 1) * width * 3);

process.stdout.write(
  Buffer.concat([Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]), chunk('IHDR', header), chunk('IDAT', deflateSync(rows)), chunk('IEND', Buffer.alloc(0))]),
);
