//! Avatar experiments: new avatar types as hand drawn 14x16 braille dot sprites (7x4 cells, the
//! size of every avatar). 4 categories: monolith, critters, frogs, mushrooms.
//!
//! Art: 16 rows of 14 chars per frame.
//! - `.` off
//! - `#` frame (the outline)
//! - `o` accent (cheeks, spots, a glow)
//! - `@` eye: on, blinks by status like the regi eyes
//! - `E` eye pattern anchor (monolith): the regi pattern centered there, 2 dots per pattern step
//!
//! Status (0 working, 1 thinking, 2 idle, 3 blocked, 4 done):
//! - working: the `work` loop, eyes talk (regi blinks)
//! - thinking: the `work` loop at 0.4x, eyes blink slow
//! - idle: the `idle` loop (mostly the rest frame), eyes blink now and then
//! - blocked: the rest frame, a shake now and then, warn color, eyes flash left / right
//! - done: the rest frame, muted, eyes shut

mod critters;
mod frogs;
mod monolith;
mod mushrooms;

use crate::glyph::{BG, CORAL, Cell, INK, MUTED, Rgb, WARN, mix};
use crate::regi;

pub const DW: usize = 14;
pub const DH: usize = 16;

/// 1 frame: 16 rows of 14 chars.
pub type Art = [&'static str; DH];

/// 1 step of a loop: the frame, its seconds, the dots it lifts the sprite (a hop).
pub type Step = (usize, f32, i32);

pub struct Sprite {
    pub name: &'static str,
    /// What the sprite is: shown in the head line.
    pub about: &'static str,
    pub frames: &'static [Art],
    /// Working loop: (frame, seconds, dots up: a hop).
    pub work: &'static [Step],
    /// Idle loop: (frame, seconds, dots up).
    pub idle: &'static [Step],
    /// Natural colors: frame, accent, eye.
    pub colors: (Rgb, Rgb, Rgb),
    /// Eye pattern (monolith only): the regi pattern at `E`.
    pub pattern: Option<regi::Pattern>,
    pub talk: regi::Talk,
    pub blink: usize,
    pub phase: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Monolith,
    Critters,
    Frogs,
    Mushrooms,
}

impl Category {
    pub fn all(self) -> &'static [Sprite] {
        match self {
            Category::Monolith => monolith::all(),
            Category::Critters => critters::all(),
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

/// Frame and lift of LOOP at time T (the loop repeats).
fn frame_at(lp: &[Step], t: f32) -> (usize, i32) {
    let total: f32 = lp.iter().map(|step| step.1).sum();
    if lp.is_empty() || total <= 0.0 {
        return (0, 0);
    }
    let mut u = t.rem_euclid(total);
    for &(f, s, up) in lp {
        if u < s {
            return (f, up);
        }
        u -= s;
    }
    (lp[0].0, lp[0].2)
}

/// Eye dot K (of N, GROUP 0 left / 1 right) on at time T for status S.
fn eye_on(sp: &Sprite, s: usize, t: f32, k: usize, group: usize) -> bool {
    match s {
        0 => !regi::blinks(sp.talk, group, t),
        1 => !regi::blinks_slow(sp.talk, group, t),
        2 => {
            let p = 2.6 + sp.blink as f32 * 0.7;
            let u = t.rem_euclid(p);
            match sp.blink % 2 {
                0 => u > 0.14,
                _ => !(u < 0.1 || (0.22..0.32).contains(&u)),
            }
        }
        3 => ((t * 4.0) as usize).is_multiple_of(2) == (group == 0),
        _ => k == usize::MAX,
    }
}

/// 14x16 dots of SP at time T, status S (0 off, 1 frame, 2 eye, 3 accent). EYES: the pattern
/// for all (monolith; None: the sprite's own).
pub fn dots(sp: &Sprite, s: usize, t: f32, eyes: Option<regi::Pattern>) -> Vec<u8> {
    let t = t + sp.phase;
    let (frame, up) = match s {
        0 => frame_at(sp.work, t),
        1 => frame_at(sp.work, t * 0.4),
        2 => frame_at(sp.idle, t),
        _ => (0, 0),
    };
    let art = &sp.frames[frame.min(sp.frames.len() - 1)];
    // blocked: a 1 dot shake now and then
    let shift: i32 = if s == 3 && (t * 0.8).fract() < 0.2 { if ((t * 18.0) as i32) % 2 == 0 { 1 } else { -1 } } else { 0 };
    let mut out = vec![0u8; DW * DH];
    let mut anchor = None;
    let mut k = 0;
    for (y, row) in art.iter().enumerate() {
        let ny = y as i32 - up;
        if !(0..DH as i32).contains(&ny) {
            continue;
        }
        for (x, ch) in row.chars().take(DW).enumerate() {
            let nx = x as i32 + shift;
            if !(0..DW as i32).contains(&nx) {
                continue;
            }
            let at = ny as usize * DW + nx as usize;
            out[at] = match ch {
                '#' => 1,
                'o' => 3,
                '@' => {
                    k += 1;
                    if eye_on(sp, s, t, k - 1, usize::from(x >= DW / 2)) { 2 } else { 0 }
                }
                'E' => {
                    anchor = Some((nx, ny));
                    0
                }
                _ => 0,
            };
        }
    }
    let Some((ax, ay)) = anchor else { return out };
    let pat = eyes.or(sp.pattern).unwrap_or(regi::Pattern::Rock);
    for (i, &(px, py)) in pat.dots().iter().enumerate() {
        if !regi::lit(pat, sp.talk, sp.blink, s, t, i) {
            continue;
        }
        let (x, y) = (ax + (px * 2.0).round() as i32, ay + (py * 2.0).round() as i32);
        if (0..DW as i32).contains(&x) && (0..DH as i32).contains(&y) {
            out[y as usize * DW + x as usize] = 2;
        }
    }
    out
}

/// Frame, accent, eye color of SP for status S and PALETTE (0 status, 1 natural).
fn colors(sp: &Sprite, s: usize, palette: usize) -> (Rgb, Rgb, Rgb) {
    let (frame, accent, eye) = if palette == 1 { sp.colors } else { (mix(MUTED, CORAL, 0.5), CORAL, CORAL) };
    match s {
        3 => (WARN, WARN, WARN),
        4 => {
            let dim = mix(BG, MUTED, 0.7);
            (dim, dim, MUTED)
        }
        1 | 2 if palette == 0 => (MUTED, MUTED, INK),
        _ => (frame, accent, eye),
    }
}

const BIT: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// 7x4 cells of SP. 1 color per cell: eye, else accent, else frame (eye and accent dots win the
/// cell: the art keeps them in their own cells where the color matters).
pub fn render(sp: &Sprite, s: usize, t: f32, eyes: Option<regi::Pattern>, palette: usize) -> Vec<Cell> {
    let dots = dots(sp, s, t, eyes);
    let (frame_c, accent_c, eye_c) = colors(sp, s, palette);
    let mut out = Vec::with_capacity(DW * DH / 8);
    for cy in 0..DH / 4 {
        for cx in 0..DW / 2 {
            let (mut bits, mut kinds) = (0u32, [0usize; 4]);
            for dy in 0..4 {
                for dx in 0..2 {
                    let d = dots[(cy * 4 + dy) * DW + cx * 2 + dx];
                    if d > 0 {
                        bits |= BIT[dy][dx];
                        kinds[d as usize] += 1;
                    }
                }
            }
            let fg = if kinds[2] > 0 {
                eye_c
            } else if kinds[3] > 0 {
                accent_c
            } else {
                frame_c
            };
            let ch = if bits == 0 { ' ' } else { char::from_u32(0x2800 + bits).unwrap_or(' ') };
            out.push(Cell { ch, fg, bg: None });
        }
    }
    out
}

/// Builds a sprite with the common defaults; I seeds talk, blink, phase.
pub const fn sprite(name: &'static str, about: &'static str, frames: &'static [Art], i: usize) -> Sprite {
    Sprite {
        name,
        about,
        frames,
        work: &[(0, 0.3, 0), (1, 0.3, 0)],
        idle: &[(0, 3.0, 0), (1, 0.4, 0)],
        colors: (INK, CORAL, INK),
        pattern: None,
        talk: regi::TALKS[i % 8],
        blink: i % 2,
        phase: i as f32 * 1.37,
    }
}

/// 7x4 cells of frame F of SP, every eye on (the sprites preview).
pub fn render_frame(sp: &Sprite, f: usize) -> Vec<Cell> {
    let one = Sprite { work: &[], idle: &[], frames: std::slice::from_ref(&sp.frames[f]), ..*sp };
    render(&one, 0, 1000.0, None, 1)
}
