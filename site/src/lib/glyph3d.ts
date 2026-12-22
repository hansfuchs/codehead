/** The site's glyph-dither 3D models: a ray march, 1 glyph per cell, 0 DOM. A new one: 1 entry in MODELS. */

type Vec = [number, number, number];
type Part =
  | { kind: string; c: Vec; h: Vec; r: number; rx: number; ink?: string }
  | { kind: 'cloud'; blobs: [number, number, number, number][] };
/** Glyph code (0 none, 1 '·', 2 ':', 3 '=', 4 '□', 5 '■'), its alpha, and whose code it is (lib/ways.ts INKS). */
export type Glyph = [number, number, string?];

export const MODELS: Record<string, Part[]> = {
  laptop: [
    { c: [0, -0.3, -0.12], h: [0.64, 0.032, 0.44], r: 0.03, rx: 0, kind: 'base' },
    { c: [0, 0.1, 0.38], h: [0.64, 0.42, 0.022], r: 0.02, rx: 0.28, kind: 'screen' },
  ],
  macmini: [{ c: [0, -0.08, 0], h: [0.6, 0.23, 0.6], r: 0.1, rx: 0, kind: 'mini' }],
  workstation: [{ c: [0, 0, 0], h: [0.32, 0.72, 0.64], r: 0.05, rx: 0, kind: 'tower' }],
  sheet: [{ c: [0, 0, 0], h: [0.68, 0.09, 0.68], r: 0.05, rx: 0, kind: 'sheet', ink: 'you' }],
  stack: ['enoch', 'hal', 'eva'].map((ink, k) => ({ c: [0, k * 0.5 - 0.5, 0], h: [0.68, 0.09, 0.68], r: 0.05, rx: 0, kind: 'sheet', ink })),
  e2b: [
    { c: [0, 0.22, 0], h: [0.3, 0.3, 0.3], r: 0.03, rx: 0, kind: 'cube' },
    {
      kind: 'cloud',
      blobs: [
        [-0.5, -0.32, 0.05, 0.3],
        [-0.15, -0.2, -0.1, 0.38],
        [0.25, -0.22, -0.05, 0.36],
        [0.6, -0.33, 0.05, 0.27],
        [0.05, -0.3, 0.35, 0.33],
        [-0.35, -0.33, 0.35, 0.27],
        [0.1, -0.33, -0.45, 0.3],
      ],
    },
  ],
};

/** Cells per model side. */
export const CELLS = 44;
/** The camera looks down on the models. */
const PITCH_ANGLE = -0.5;
const LIGHT: Vec = (() => {
  const v: Vec = [-0.55, 0.6, -0.7];
  const len = Math.hypot(...v);

  return v.map((x) => x / len) as Vec;
})();

const rotX = (v: Vec, a: number): Vec => {
  const [cos, sin] = [Math.cos(a), Math.sin(a)];

  return [v[0], v[1] * cos - v[2] * sin, v[1] * sin + v[2] * cos];
};
const rotY = (v: Vec, a: number): Vec => {
  const [cos, sin] = [Math.cos(a), Math.sin(a)];

  return [v[0] * cos + v[2] * sin, v[1], -v[0] * sin + v[2] * cos];
};
export const hash = (x: number, y: number) => {
  const n = Math.sin(x * 127.1 + y * 311.7) * 43758.5453;

  return n - Math.floor(n);
};

function local(part: Part, p: Vec): Vec {
  if (!('c' in part)) return p;

  return rotX([p[0] - part.c[0], p[1] - part.c[1], p[2] - part.c[2]], -part.rx);
}

function distance(part: Part, p: Vec): number {
  if ('blobs' in part) {
    // a low cloud: blobs squashed in y, joined smoothly
    let d = 1e9;

    for (const [x, y, z, r] of part.blobs) {
      const blob = Math.hypot(p[0] - x, (p[1] - y) * 1.35, p[2] - z) / 1.35 - r / 1.35;
      const k = 0.12;
      const hk = Math.max(k - Math.abs(d - blob), 0) / k;

      d = Math.min(d, blob) - hk * hk * k * 0.25;
    }

    return d;
  }

  const q = local(part, p).map((x, i) => Math.abs(x) - (part.h[i]! - part.r));

  return Math.hypot(...q.map((x) => Math.max(x, 0))) + Math.min(Math.max(...q), 0) - part.r;
}

function scene(parts: Part[], p: Vec): [number, Part] {
  let best = 1e9;
  let hit = parts[0]!;

  for (const part of parts) {
    const d = distance(part, p);

    if (d < best) [best, hit] = [d, part];
  }

  return [best, hit];
}

function march(parts: Part[], o: Vec, d: Vec): { p: Vec; part: Part } | null {
  let t = 3.3;

  for (let step = 0; step < 56; step++) {
    const p: Vec = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
    const [dist, part] = scene(parts, p);
    if (dist < 0.004) return { p, part };

    t += dist;
    if (t > 7) return null;
  }

  return null;
}

function normal(parts: Part[], p: Vec): Vec {
  const e = 0.003;
  const at = (x: number, y: number, z: number) => scene(parts, [p[0] + x, p[1] + y, p[2] + z])[0];
  const n: Vec = [at(e, 0, 0) - at(-e, 0, 0), at(0, e, 0) - at(0, -e, 0), at(0, 0, e) - at(0, 0, -e)];
  const len = Math.hypot(...n) || 1;

  return n.map((x) => x / len) as Vec;
}

/** The lines of code on a sheet: on yours, 2 lines are DMON's and the text cursor stands behind your last one. */
function codeLine(ink: string | undefined, lp: Vec): Glyph | null {
  const row = Math.floor((lp[2] + 1) * 9);
  const end = 0.1 + 0.4 * Math.sin(row * 7);
  const yours = ink === 'you';

  if (row % 2 && lp[0] < end) return [5, 0.9, yours && (row === 7 || row === 9) ? 'dmon' : ink];
  if (yours && row === 3 && lp[0] > end + 0.04 && lp[0] < end + 0.12) return [5, 1, 'cursor'];

  return null;
}

/** The details on a model's faces: keyboard, vents, LEDs, ports. */
function detail({ kind, ink }: { kind: string; ink?: string }, ln: Vec, lp: Vec, b: number): Glyph | null {
  const front = ln[2] < -0.9;

  if (kind === 'base' && ln[1] > 0.9 && Math.abs(lp[0]) < 0.52 && lp[2] > -0.05 && lp[2] < 0.36) return [2, 0.5 * b + 0.2];
  if (kind === 'tower' && front && Math.abs(lp[1] + 0.25) < 0.36 && Math.abs(lp[0]) < 0.2 && Math.floor((lp[1] + 1) * 22) % 2) return [1, 0.4];
  if (kind === 'tower' && front && Math.abs(lp[1] - 0.55) < 0.05 && Math.abs(lp[0]) < 0.05) return [5, 0.9];
  if (kind === 'mini' && front && Math.abs(lp[1]) < 0.04 && Math.abs(lp[0] - 0.45) < 0.04) return [5, 0.9];
  if (kind === 'mini' && front && Math.abs(lp[1]) < 0.04 && Math.abs(Math.abs(lp[0] + 0.35) - 0.08) < 0.03) return [4, 0.5];
  if (kind === 'sheet' && ln[1] > 0.9 && lp[0] > -0.5) return codeLine(ink, lp);

  return null;
}

function shade(parts: Part[], hit: { p: Vec; part: Part }, yaw: number, pitch: number, i: number, j: number): Glyph {
  const n = normal(parts, hit.p);
  const nv = rotX(rotY(n, yaw), pitch);
  const b = 0.15 + 0.85 * Math.max(0, nv[0] * LIGHT[0] + nv[1] * LIGHT[1] + nv[2] * LIGHT[2]);
  const noise = hash(i, j);
  const { part } = hit;
  if ('blobs' in part) return b > 0.6 ? [noise < 0.1 ? 4 : 3, 0.3 + 0.5 * b] : [noise < 0.7 ? 2 : 1, 0.25 + 0.5 * b];

  const ln = rotX(n, -part.rx);

  // a rounded edge: the normal leaves the face axes; it glows only where the light hits it
  if (Math.max(...ln.map(Math.abs)) < 0.93) {
    if (b > 0.6) return [noise < 0.15 ? 4 : 5, 0.7 + 0.3 * b];
    if (b > 0.35) return [4, 0.4 + 0.4 * b];
  }

  const own = detail(part, ln, local(part, hit.p), b);
  if (own) return own;
  if (b > 0.66) return [noise < 0.06 ? 4 : 3, 0.35 + 0.6 * b];
  if (b > 0.28) return [3, 0.15 + 0.6 * b];

  return [noise < 0.7 ? 2 : 1, 0.25 + 0.5 * b];
}

/** The outline: every cell on the shape's border, so each side, the dark left one too, reads. */
function outline(cells: Glyph[], side: number): Glyph[] {
  const empty = (x: number, y: number) => x < 0 || y < 0 || x >= side || y >= side || !cells[y * side + x]![0];

  return cells.map((cell, index) => {
    const [x, y] = [index % side, Math.floor(index / side)];
    if (!cell[0] || !(empty(x - 1, y) || empty(x + 1, y) || empty(x, y - 1) || empty(x, y + 1))) return cell;

    return [cell[1] > 0.6 ? 5 : 4, Math.max(cell[1], 0.65), cell[2]];
  });
}

/** 1 frame of model NAME: it turns a little and floats, each model on its own PHASE. */
export function renderModel(name: string, time: number, phase: number, { side = CELLS, pitch = PITCH_ANGLE } = {}): Glyph[] {
  const yaw = 0.5 + 0.18 * Math.sin(time * 0.45 + phase);
  const bob = 0.04 * Math.sin(time * 0.9 + phase * 1.7);
  const parts = MODELS[name] ?? [];
  const dir = rotY(rotX([0, 0, 1], -pitch), -yaw);
  const cells: Glyph[] = [];

  for (let j = 0; j < side; j++) {
    for (let i = 0; i < side; i++) {
      const vx = ((i + 0.5) / side - 0.5) * 2.2;
      const vy = -((j + 0.5) / side - 0.5) * 2.2 - bob;
      const hit = march(parts, rotY(rotX([vx, vy, -5], -pitch), -yaw), dir);

      cells.push(hit ? shade(parts, hit, yaw, pitch, i, j) : [0, 0]);
    }
  }

  return outline(cells, side);
}
