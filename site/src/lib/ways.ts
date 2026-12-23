/** The 2 ways to work: `<ways-loop view="inside|outside">` draws who is on the loop around the code. */

import { AGENTS, CrewBase, DOTS } from './crew.ts';
import { renderModel, type Glyph } from './glyph3d.ts';
import { drawGlyph } from './machines.ts';

const [EVA, HAL, DMON, ENOCH] = [0, 1, 2, 3];
const ROOM = '#120700';
const EMBER = '#e0681c';
const BONE = '#ece0d2';
/** Whose code a line of the models is (glyph3d.ts `codeLine`). */
const INKS: Record<string, string> = {
  you: '#ff964a',
  cursor: BONE,
  ...Object.fromEntries(AGENTS.map(({ name, color }) => [name.toLowerCase(), color])),
};
/** Finer and steeper than the machines: the code lines on top must read. */
const VIEW = { side: 72, pitch: -0.72 };
/** CSS px per glyph of the loop. */
const PITCH = 5;
/** Seconds per round of the light: a divisor of the crew's 24 s loop, so it never jumps. */
const ROUND = 12;

/** The model's glyphs; a lit cell with no lit neighbour is the end of a hidden line: it goes dark. */
function still(name: string): Glyph[] {
  const cells = renderModel(name, 0, 0, VIEW);

  return cells.map((cell, k) => {
    const alone = ![1, -1, VIEW.side, -VIEW.side].some((step) => cells[k + step]?.[2] === cell[2]);

    return cell[2] && cell[2] !== 'cursor' && alone ? [3, 0.4] : cell;
  });
}

/** 1 glyph in a cell of SIZE css px. */
function glyphAt(ctx: CanvasRenderingContext2D, glyph: number, x: number, y: number, size: number, alpha: number, color: string): void {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(size / 6, size / 6);
  drawGlyph(ctx, glyph, 0, 0, alpha, color);
  ctx.restore();
}

function name(ctx: CanvasRenderingContext2D, text: string, x: number, y: number, size: number, color: string): void {
  ctx.globalAlpha = 1;
  ctx.font = `500 ${size}px Switzer, sans-serif`;
  ctx.textAlign = 'center';
  ctx.fillStyle = color;
  ctx.fillText(text, x, y);
}

/** Clears the loop behind a face or a name. */
function gap(ctx: CanvasRenderingContext2D, x: number, y: number, width: number, height: number): void {
  ctx.globalAlpha = 1;
  ctx.fillStyle = ROOM;
  ctx.fillRect(x - width / 2, y, width, height);
}

class WaysLoop extends CrewBase {
  #inside = false;
  #model: Glyph[] = [];
  #last = 0;
  #ro?: ResizeObserver;

  protected build() {
    this.#inside = this.getAttribute('view') === 'inside';
    this.#model = still(this.#inside ? 'sheet' : 'stack');
    this.#ro = new ResizeObserver(() => this.#paint(this.#last));
    this.#ro.observe(this);
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    this.#ro?.disconnect();
  }

  protected frame(time: number) {
    // 30 fps: the light is slow
    if (Math.abs(time - this.#last) < 1 / 30) return;
    this.#paint(time);
  }

  #paint(time: number) {
    this.#last = time;
    const canvas = this.querySelector('canvas');
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;

    const ratio = window.devicePixelRatio || 1;
    const [width, height] = [this.clientWidth, this.clientHeight];

    // setting the size also clears the canvas
    [canvas.width, canvas.height] = [Math.round(width * ratio), Math.round(height * ratio)];
    ctx.scale(ratio, ratio);

    const radius = Math.min(width * 0.4, (height - 130) / 2);
    const [cx, cy] = [width / 2, radius + 36];
    // clockwise from the top, evenly spread; undefined: you
    const crew = this.#inside ? [DMON, undefined] : [HAL, ENOCH, EVA];
    const colors = crew.map((agent) => (agent === undefined ? EMBER : AGENTS[agent]!.color));

    this.#ring(ctx, cx, cy, radius, colors, time);
    this.#code(ctx, cx, cy, (radius * 1.5) / VIEW.side, time);
    crew.forEach((agent, i) => {
      const turn = (i / crew.length) * 2 * Math.PI;

      if (agent !== undefined) this.#face(ctx, agent, cx + Math.sin(turn) * radius, cy - Math.cos(turn) * radius, radius / 48, time);
    });
    // outside the loop: 1 line down to you
    if (!this.#inside) for (let y = cy + radius + PITCH; y < height - 46; y += PITCH) glyphAt(ctx, 3, cx, y, PITCH, 0.5, EMBER);

    const you = this.#inside ? cy + radius : height - 26;

    gap(ctx, cx, you - 16, 62, 32);
    name(ctx, 'You', cx, you + 6, 18, BONE);
  }

  /** The loop: the part around each face in its color, 1 slow light on its way round. */
  #ring(ctx: CanvasRenderingContext2D, cx: number, cy: number, radius: number, colors: string[], time: number) {
    const light = this.still ? 0.2 : (time / ROUND) % 1;
    const steps = Math.ceil((2 * Math.PI * radius) / PITCH) * 2;
    let last = '';

    for (let step = 0; step < steps; step++) {
      const turn = step / steps;
      const x = Math.round((cx + Math.sin(turn * 2 * Math.PI) * radius) / PITCH) * PITCH;
      const y = Math.round((cy - Math.cos(turn * 2 * Math.PI) * radius) / PITCH) * PITCH;
      if (`${x},${y}` === last) continue;

      last = `${x},${y}`;

      const behind = (light - turn + 1) % 1;
      const alpha = (this.#inside ? 0.62 : 0.5) + 0.38 * Math.max(0, 1 - behind / 0.12);

      glyphAt(ctx, alpha > 0.8 ? 5 : 3, x, y, PITCH, alpha, colors[Math.round(turn * colors.length) % colors.length]!);
    }
  }

  #code(ctx: CanvasRenderingContext2D, cx: number, cy: number, size: number, time: number) {
    const { side } = VIEW;
    const blink = this.still || time % 1.5 < 0.9;

    this.#model.forEach(([glyph, alpha, ink], k) => {
      if (!glyph || (ink === 'cursor' && !blink)) return;
      const [x, y] = [cx + ((k % side) - side / 2) * size, cy + (Math.floor(k / side) - side / 2) * size];

      glyphAt(ctx, glyph, x, y, size, ink ? alpha : alpha * 0.62, ink ? INKS[ink]! : EMBER);
    });
  }

  /** The agent's avatar, 14 x 16 dots of DOT css px, its name below. */
  #face(ctx: CanvasRenderingContext2D, agent: number, x: number, y: number, dot: number, time: number) {
    const { color, name: label } = AGENTS[agent]!;
    const [left, top] = [x - 7 * dot, y - 8 * dot];
    const frames = this.d!.avatars[agent]!.status.working;
    // 1.3 s apart: 0 agents move in step
    const at = this.still ? 0 : Math.floor((time + agent * 1.3) * this.d!.fps) % frames.length;

    gap(ctx, x, top - 6, 14 * dot + 12, 16 * dot + 30);
    ctx.fillStyle = color;
    frames[at]!.forEach((row, r) => {
      [...row].forEach((ch, c) => {
        const bits = ch.codePointAt(0)! - 0x2800;
        if (bits <= 0 || bits > 255) return;

        DOTS.forEach(([dx, dy], bit) => {
          if (bits & (1 << bit)) ctx.fillRect(left + (c * 2 + dx) * dot, top + (r * 4 + dy) * dot, dot * 0.66, dot * 0.66);
        });
      });
    });
    name(ctx, label, x, top + 16 * dot + 15, 14, color);
  }
}

export function defineWays(): void {
  if (!customElements.get('ways-loop')) customElements.define('ways-loop', WaysLoop);
}
