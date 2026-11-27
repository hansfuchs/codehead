//! Avatar experiments: new avatar types in the style of GEO A: a tone field per dot (0 empty,
//! 1 full), ordered dithering into 14x16 braille dots (7x4 cells), the cell color by its mean
//! tone. 0 outlines, 0 cartoon features: the shape and its shading carry it.
//!
//! - monolith: the website's stone at angles; only the regi eye pattern plays
//! - frogs: the mudborne small frog in 10 poses; its 2 eyes play like regi eyes
//! - mushrooms: real species by silhouette and texture, 0 eyes; light and spores play
//!
//! Status (0 working, 1 thinking, 2 idle, 3 blocked, 4 done): the category's motion at its tempo;
//! blocked: a shake now and then, warn color; done: dim, still, eyes shut.

mod frogs;
mod monolith;
mod mushrooms;

use crate::glyph::{BG, CORAL, Cell, INK, MUTED, Rgb, WARN, mix};
use crate::regi;

pub const DW: usize = 14;
pub const DH: usize = 16;

/// 1 frame of a sprite before dithering.
pub struct Frame {
    /// DW x DH tones, 0..1 (0: empty).
    pub tone: Vec<f32>,
    /// Eye dots: x, y, group (0 left, 1 right). A 1 dot halo around each is cleared.
    pub eyes: Vec<(i32, i32, usize)>,
    /// The regi pattern's center (monolith): the pattern is cleared out of the stone and lit.
    pub pattern_at: Option<(i32, i32)>,
    /// Dots on whatever the tone (spores).
    pub forced: Vec<(i32, i32)>,
}

impl Frame {
    pub fn new() -> Frame {
        Frame { tone: vec![0.0; DW * DH], eyes: Vec::new(), pattern_at: None, forced: Vec::new() }
    }

    /// Paints TONE where INSIDE holds (later paints win).
    pub fn paint(&mut self, inside: impl Fn(f32, f32) -> bool, tone: impl Fn(f32, f32) -> f32) {
        for y in 0..DH {
            for x in 0..DW {
                let (fx, fy) = (x as f32, y as f32);
                if inside(fx, fy) {
                    self.tone[y * DW + x] = tone(fx, fy).clamp(0.0, 1.0);
                }
            }
        }
    }

    pub fn clear(&mut self, inside: impl Fn(f32, f32) -> bool) {
        self.paint(inside, |_, _| 0.0);
    }
}

/// Inside the ellipse at (CX, CY) with radii RX, RY: its value ≤ 1.
pub fn ell(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    ((x - cx) / rx).powi(2) + ((y - cy) / ry).powi(2)
}

/// Inside the polygon POINTS (even-odd).
pub fn poly(x: f32, y: f32, points: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = points.len() - 1;
    for i in 0..points.len() {
        let (xi, yi) = points[i];
        let (xj, yj) = points[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// The motion of a status: TIME as the status plays it and how much it moves (0 still).
pub struct Motion {
    pub t: f32,
    pub amount: f32,
    pub status: usize,
}

impl Motion {
    fn of(status: usize, t: f32) -> Motion {
        let (t, amount) = match status {
            0 => (t, 1.0),
            1 => (t * 0.4, 0.7),
            2 => (t * 0.25, 0.35),
            3 => (1.3, 0.0),
            _ => (0.0, 0.0),
        };
        Motion { t, amount, status }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Stone(usize),
    Frog(usize),
    Mushroom(usize),
}

pub struct Sprite {
    pub name: &'static str,
    pub about: &'static str,
    pub kind: Kind,
    /// Natural colors: body, eye.
    pub colors: (Rgb, Rgb),
    /// Eye pattern (monolith only).
    pub pattern: Option<regi::Pattern>,
    pub talk: regi::Talk,
    pub blink: usize,
    pub phase: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Monolith,
    Frogs,
    Mushrooms,
}

impl Category {
    pub fn all(self) -> &'static [Sprite] {
        match self {
            Category::Monolith => monolith::all(),
            Category::Frogs => frogs::all(),
            Category::Mushrooms => mushrooms::all(),
        }
    }

    /// The category has regi eye patterns (the eyes filter applies).
    pub fn patterned(self) -> bool {
        self == Category::Monolith
    }
}

/// Palettes: status colors (as regi) or the sprite's own.
pub const PALETTES: [&str; 2] = ["status", "natural"];

const BAYER: [[f32; 4]; 4] = [[0.0, 8.0, 2.0, 10.0], [12.0, 4.0, 14.0, 6.0], [3.0, 11.0, 1.0, 9.0], [15.0, 7.0, 13.0, 5.0]];

/// Eye dot of GROUP on at time T for status S (as the regi eyes).
fn eye_on(sp: &Sprite, s: usize, t: f32, group: usize) -> bool {
    match s {
        0 => !regi::blinks(sp.talk, group, t),
        1 => !regi::blinks_slow(sp.talk, group, t),
        2 => {
            let period = 2.6 + sp.blink as f32 * 0.7;
            t.rem_euclid(period) > 0.14
        }
        3 => ((t * 4.0) as usize).is_multiple_of(2) == (group == 0),
        _ => false,
    }
}

/// The sprite shrunk to INSET around its bottom center: 1 dot of air at the sides and the top,
/// so the blocked shake and the hop never push a part out of the box; the floor stays the floor.
const INSET: f32 = 0.86;

fn inset(frame: Frame) -> Frame {
    let (cx, floor) = ((DW - 1) as f32 / 2.0, (DH - 1) as f32);
    let near = |x: f32, y: f32| ((cx + (x - cx) * INSET).round() as i32, (floor + (y - floor) * INSET).round() as i32);
    let mut tone = vec![0.0; DW * DH];
    for y in 0..DH {
        for x in 0..DW {
            // the source dot this one shows (nearest)
            let (sx, sy) = ((cx + (x as f32 - cx) / INSET).round(), (floor + (y as f32 - floor) / INSET).round());
            if (0.0..DW as f32).contains(&sx) && (0.0..DH as f32).contains(&sy) {
                tone[y * DW + x] = frame.tone[sy as usize * DW + sx as usize];
            }
        }
    }
    Frame {
        tone,
        eyes: frame.eyes.iter().map(|&(x, y, group)| {
            let (nx, ny) = near(x as f32, y as f32);
            (nx, ny, group)
        }).collect(),
        pattern_at: frame.pattern_at.map(|(x, y)| near(x as f32, y as f32)),
        forced: frame.forced.iter().map(|&(x, y)| near(x as f32, y as f32)).collect(),
    }
}

/// 14x16 dots of SP at time T, status S (0 off, 1 body, 2 eye) and their tones.
pub fn dots(sp: &Sprite, s: usize, t: f32, eyes: Option<regi::Pattern>) -> (Vec<u8>, Vec<f32>) {
    let t = t + sp.phase;
    let motion = Motion::of(s, t);
    let frame = match sp.kind {
        Kind::Stone(i) => monolith::frame(i),
        Kind::Frog(i) => frogs::frame(i, &motion),
        Kind::Mushroom(i) => mushrooms::frame(i, &motion),
    };
    let frame = inset(frame);
    let shift: i32 = if s == 3 && (t * 0.8).fract() < 0.2 { if ((t * 18.0) as i32) % 2 == 0 { 1 } else { -1 } } else { 0 };
    let mut tone = frame.tone;
    let mut lit = vec![0u8; DW * DH];
    let set = |lit: &mut Vec<u8>, x: i32, y: i32, value: u8| {
        if (0..DW as i32).contains(&x) && (0..DH as i32).contains(&y) {
            lit[y as usize * DW + x as usize] = value;
        }
    };
    for &(ex, ey, _) in &frame.eyes {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (0, 0)] {
            let (x, y) = (ex + dx, ey + dy);
            if (0..DW as i32).contains(&x) && (0..DH as i32).contains(&y) {
                tone[y as usize * DW + x as usize] = 0.0;
            }
        }
    }
    let pattern = frame.pattern_at.map(|at| (at, eyes.or(sp.pattern).unwrap_or(regi::Pattern::Ice)));
    // the light from the top left: an empty dot above or left of the body lights its edge
    let rim: Vec<bool> = (0..DW * DH)
        .map(|at| {
            let (x, y) = (at % DW, at / DW);
            tone[at] > 0.0 && (x == 0 || tone[at - 1] == 0.0 || y == 0 || tone[at - DW] == 0.0)
        })
        .collect();
    for (at, lit_edge) in rim.iter().enumerate() {
        if *lit_edge {
            tone[at] = (tone[at] + 0.4).min(1.0);
        }
    }
    if let Some(((ax, ay), pat)) = pattern {
        // the socket: the pattern's box thinned out of the stone, as on the website
        let xs = pat.dots().iter().map(|p| (p.0 * 2.0).round() as i32);
        let ys = pat.dots().iter().map(|p| (p.1 * 2.0).round() as i32);
        let (x0, x1) = (xs.clone().min().unwrap_or(0), xs.max().unwrap_or(0));
        let (y0, y1) = (ys.clone().min().unwrap_or(0), ys.max().unwrap_or(0));
        for y in ay + y0..=ay + y1 {
            for x in ax + x0..=ax + x1 {
                if (0..DW as i32).contains(&x) && (0..DH as i32).contains(&y) {
                    tone[y as usize * DW + x as usize] = tone[y as usize * DW + x as usize].min(0.12);
                }
            }
        }
    }
    for y in 0..DH {
        for x in 0..DW {
            let value = tone[y * DW + x];
            if value > (BAYER[y % 4][x % 4] + 0.5) / 16.0 {
                set(&mut lit, x as i32 + shift, y as i32, 1);
            }
        }
    }
    for &(x, y) in &frame.forced {
        set(&mut lit, x + shift, y, 1);
    }
    for &(x, y, group) in &frame.eyes {
        if eye_on(sp, s, t, group) {
            set(&mut lit, x + shift, y, 2);
        }
    }
    if let Some(((ax, ay), pat)) = pattern {
        for (i, &(px, py)) in pat.dots().iter().enumerate() {
            if regi::lit(pat, sp.talk, sp.blink, s, t, i) {
                set(&mut lit, ax + (px * 2.0).round() as i32 + shift, ay + (py * 2.0).round() as i32, 2);
            }
        }
    }
    (lit, tone)
}

/// Body and eye color of SP for status S and PALETTE (0 status, 1 natural).
fn colors(sp: &Sprite, s: usize, palette: usize) -> (Rgb, Rgb) {
    let (body, eye) = if palette == 1 { sp.colors } else { (INK, CORAL) };
    match s {
        3 => (WARN, WARN),
        4 => (mix(BG, MUTED, 0.7), MUTED),
        _ => (body, eye),
    }
}

const BIT: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// 7x4 cells of SP. A cell with eye dots takes the eye color; else the body color, as bright as
/// the mean tone of its dots (the shading GEO A has).
pub fn render(sp: &Sprite, s: usize, t: f32, eyes: Option<regi::Pattern>, palette: usize) -> Vec<Cell> {
    let (lit, tone) = dots(sp, s, t, eyes);
    let (body, eye) = colors(sp, s, palette);
    let gain = if s == 4 { 0.6 } else { 1.0 };
    let mut out = Vec::with_capacity(DW * DH / 8);
    for cy in 0..DH / 4 {
        for cx in 0..DW / 2 {
            let (mut bits, mut eyes_in, mut sum, mut count) = (0u32, 0, 0.0, 0);
            for dy in 0..4 {
                for dx in 0..2 {
                    let at = (cy * 4 + dy) * DW + cx * 2 + dx;
                    if lit[at] > 0 {
                        bits |= BIT[dy][dx];
                        eyes_in += usize::from(lit[at] == 2);
                        sum += tone[at];
                        count += 1;
                    }
                }
            }
            let mean = if count > 0 { sum / count as f32 } else { 0.0 };
            let fg = if eyes_in > 0 { eye } else { mix(BG, body, (0.35 + 0.75 * mean).min(1.0) * gain) };
            let ch = if bits == 0 { ' ' } else { char::from_u32(0x2800 + bits).unwrap_or(' ') };
            out.push(Cell { ch, fg, bg: None });
        }
    }
    out
}

/// A sprite with the defaults; I seeds talk, blink, phase.
pub fn sprite(name: &'static str, about: &'static str, kind: Kind, colors: (Rgb, Rgb), i: usize) -> Sprite {
    Sprite { name, about, kind, colors, pattern: None, talk: regi::TALKS[i % 8], blink: i % 2, phase: i as f32 * 1.37 }
}

/// 3 frames of SP (working at 0, 0.6, 1.2 s) as 7x4 cells: the sprites preview.
pub fn preview(sp: &Sprite) -> Vec<Vec<Cell>> {
    [0.0, 0.6, 1.2].iter().map(|&t| render(sp, 0, t, None, 1)).collect()
}
