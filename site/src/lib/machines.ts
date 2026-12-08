/**
 * The remote section's machines, in the hero star's glyph dither (the models: src/lib/glyph3d.ts).
 * Between the models, faint glyph fibers; light pulses run out to the boxes and, dimmer, back home.
 *
 * `<remote-graph>` holds `canvas[data-model]` (the first one: home) and `canvas.graph-fibers`. It
 * measures where the models sit: boxes right of home → 1 curve per box; boxes below home → 1 trunk
 * down the left side, 1 branch per box. So every breakpoint gets its own routes from the CSS alone.
 *
 * Reduced motion: 1 still frame.
 */

import { CELLS, hash, renderModel } from './glyph3d.ts';

/** Device-independent units per cell. */
const PITCH = 6;
const EMBER = '204,92,16';

function drawGlyph(ctx: CanvasRenderingContext2D, glyph: number, x: number, y: number, alpha: number): void {
  ctx.fillStyle = `rgba(${EMBER},${alpha})`;
  ctx.strokeStyle = ctx.fillStyle;
  if (glyph === 5) ctx.fillRect(x, y, 5, 5);
  if (glyph === 4) ctx.strokeRect(x + 0.5, y + 0.5, 4, 4);

  if (glyph === 3) {
    ctx.fillRect(x, y + 1, 5, 1);
    ctx.fillRect(x, y + 3, 5, 1);
  }

  if (glyph === 2) {
    ctx.fillRect(x + 2, y + 1, 1, 1);
    ctx.fillRect(x + 2, y + 3, 1, 1);
  }

  if (glyph === 1) ctx.fillRect(x + 2, y + 2, 1, 1);
}

/** Sizes CANVAS's backing store to its CSS box; returns its 2d context scaled to CELL css px per glyph. */
function fit(canvas: HTMLCanvasElement, cell: number): CanvasRenderingContext2D | null {
  const ratio = window.devicePixelRatio || 1;
  const [width, height] = [Math.round(canvas.clientWidth * ratio), Math.round(canvas.clientHeight * ratio)];
  const ctx = canvas.getContext('2d');

  if (canvas.width !== width || canvas.height !== height) [canvas.width, canvas.height] = [width, height];
  if (!ctx) return null;
  const scale = (cell * ratio) / PITCH;

  ctx.setTransform(scale, 0, 0, scale, 0, 0);
  ctx.clearRect(0, 0, canvas.width / scale, canvas.height / scale);

  return ctx;
}

function drawModel(canvas: HTMLCanvasElement, name: string, time: number, phase: number): void {
  const ctx = fit(canvas, canvas.clientWidth / CELLS);

  if (!ctx) return;
  const cells = renderModel(name, time, phase);

  // strays: the hero's loose glyph clusters, blinking slowly
  for (let k = 0; k < 5; k++) {
    const [x, y] = [Math.floor(hash(k, phase * 10) * CELLS), Math.floor(hash(phase * 10, k) * CELLS)];

    if (!cells[y * CELLS + x]![0]) drawGlyph(ctx, 2 + ((k + Math.floor(time * 0.7)) % 2), x * PITCH, y * PITCH, 0.2);
  }

  cells.forEach(([glyph, alpha], index) => {
    if (glyph) drawGlyph(ctx, glyph, (index % CELLS) * PITCH, Math.floor(index / CELLS) * PITCH, alpha);
  });
}

type Point = [number, number];
type Rect = { left: number; right: number; cy: number };

/** The cells POINTS pass, in order, on a grid of CELL px. */
function snap(points: Point[], cell: number): Point[] {
  const cells: Point[] = [];

  for (const [x, y] of points) {
    const at: Point = [Math.round(x / cell), Math.round(y / cell)];
    const last = cells[cells.length - 1];

    if (!last || last[0] !== at[0] || last[1] !== at[1]) cells.push(at);
  }

  return cells;
}

function line(from: Point, to: Point): Point[] {
  const steps = Math.max(1, Math.ceil(Math.hypot(to[0] - from[0], to[1] - from[1])));

  return Array.from({ length: steps + 1 }, (_, k): Point => [from[0] + ((to[0] - from[0]) * k) / steps, from[1] + ((to[1] - from[1]) * k) / steps]);
}

/** 1 fiber per box, in px of the graph: a curve when the box sits right of home, else a trunk. */
export function routes(home: Rect, boxes: Rect[]): Point[][] {
  const inset = 8;

  if (boxes.every((box) => box.left > home.right)) {
    return boxes.map((box) => {
      const [sx, ex] = [home.right - inset, box.left + inset];
      const mid = (sx + ex) / 2;

      return Array.from({ length: 401 }, (_, k): Point => {
        const at = k / 400;
        const inv = 1 - at;

        return [inv ** 3 * sx + 3 * inv * at * mid + at ** 3 * ex, (inv ** 3 + 3 * inv * inv * at) * home.cy + (3 * inv * at * at + at ** 3) * box.cy];
      });
    });
  }

  const trunk = Math.min(...boxes.map((box) => box.left)) - 18;
  const start: Point = [home.left + inset, home.cy];
  const bend = Array.from({ length: 61 }, (_, k): Point => {
    const at = k / 60;
    const inv = 1 - at;

    return [inv * inv * start[0] + (1 - inv * inv) * trunk, start[1] + at * at * 70];
  });

  return boxes.map((box) => [...bend, ...line([trunk, start[1] + 70], [trunk, box.cy]), ...line([trunk, box.cy], [box.left + inset, box.cy])]);
}

const PULSES = [
  { speed: 0.16, offset: 0, back: false },
  { speed: 0.22, offset: 0.45, back: false },
  { speed: 0.12, offset: 0.7, back: true },
];
const TAIL = [5, 4, 3, 3, 2, 2, 1];

function drawFibers(ctx: CanvasRenderingContext2D, fibers: Point[][], time: number): void {
  fibers.forEach((cells) => cells.forEach(([x, y], index) => drawGlyph(ctx, index % 2 ? 1 : 2, x * PITCH, y * PITCH, 0.6)));
  fibers.forEach((cells, edge) => {
    PULSES.forEach((pulse) => {
      const cycle = (time * pulse.speed * (1 + edge * 0.17) + pulse.offset + edge * 0.31) % 1;

      // a pulse spends 40% of its cycle dark: the fiber rests between signals
      if (cycle > 0.6) return;
      const fade = Math.sin((Math.PI * cycle) / 0.6) * (pulse.back ? 0.55 : 1);
      const head = Math.floor((cycle / 0.6) * cells.length);

      TAIL.forEach((glyph, back) => {
        const at = cells[pulse.back ? cells.length - 1 - head + back : head - back];

        if (!at) return;
        ctx.clearRect(at[0] * PITCH, at[1] * PITCH, PITCH, PITCH);
        drawGlyph(ctx, glyph, at[0] * PITCH, at[1] * PITCH, fade * (1 - back / TAIL.length));
      });
    });
  });
}

class RemoteGraph extends HTMLElement {
  #models: HTMLCanvasElement[] = [];
  #fibers?: HTMLCanvasElement;
  #cells: Point[][] = [];
  #cell = 4;
  #raf = 0;
  #last = 0;
  #visible = false;
  #still = false;
  #io?: IntersectionObserver;
  #ro?: ResizeObserver;

  connectedCallback() {
    this.#models = [...this.querySelectorAll<HTMLCanvasElement>('canvas[data-model]')];
    this.#fibers = this.querySelector<HTMLCanvasElement>('canvas.graph-fibers') ?? undefined;
    this.#still = window.matchMedia('(prefers-reduced-motion: reduce)').matches;
    this.#ro = new ResizeObserver(() => {
      this.#measure();
      this.#draw(this.#still ? 1 : performance.now() / 1000);
    });
    this.#ro.observe(this);
    if (this.#still) return;
    this.#io = new IntersectionObserver(([entry]) => {
      this.#visible = !!entry?.isIntersecting;
      cancelAnimationFrame(this.#raf);
      if (this.#visible) this.#loop();
    });
    this.#io.observe(this);
  }

  disconnectedCallback() {
    cancelAnimationFrame(this.#raf);
    this.#io?.disconnect();
    this.#ro?.disconnect();
  }

  #measure() {
    const [home, ...boxes] = this.#models;

    if (!home || !boxes.length) return;
    const origin = this.getBoundingClientRect();
    const rect = (canvas: HTMLCanvasElement): Rect => {
      const box = canvas.getBoundingClientRect();

      return { left: box.left - origin.left, right: box.right - origin.left, cy: (box.top + box.bottom) / 2 - origin.top };
    };

    // the fibers' glyphs as big as the models' glyphs
    this.#cell = home.clientWidth / CELLS || 4;
    this.#cells = routes(rect(home), boxes.map(rect)).map((points) => snap(points, this.#cell));
  }

  #loop = () => {
    if (!this.#visible) return;
    this.#raf = requestAnimationFrame(this.#loop);
    const now = performance.now();

    // 30 fps: the ray march is the costly part
    if (now - this.#last < 1000 / 30) return;
    this.#last = now;
    this.#draw(now / 1000);
  };

  #draw(time: number) {
    this.#models.forEach((canvas, index) => drawModel(canvas, canvas.dataset.model ?? '', time, index * 1.3));
    const ctx = this.#fibers && fit(this.#fibers, this.#cell);

    if (ctx) drawFibers(ctx, this.#cells, time);
  }
}

export function defineMachines(): void {
  if (!customElements.get('remote-graph')) customElements.define('remote-graph', RemoteGraph);
}
