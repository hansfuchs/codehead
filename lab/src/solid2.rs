//! Lab only: GEO A, solid 2. The same shapes and motions, drawn to keep their shape while they
//! move:
//! - 4 rays per dot (2x2): a bar thinner than the dot grid still lands on a dot
//! - thin parts and borders drawn whole (a bar, a rim: they hold while the shape moves); only
//!   the inside of a face dithered by light, as before
//! - 0 Bayer jitter while thinking (it broke the shape every frame): a slow light breath instead
//! - motion with holds: the turn eases into a readable pose every 1.6 s instead of a constant spin

use crate::avatar::glyph::{Cell, bayer, color};
use crate::avatar::sdf::{Px, Shape, V};
use crate::avatar::{STATUSES, Status, geo_at, geo_view};

const DW: usize = 14;
const DH: usize = 16;
/// Rays per dot, per axis.
const SUB: usize = 2;

/// Time with holds: the motion runs, then eases into a pause, every PERIOD seconds.
fn hold(t: f32) -> f32 {
    const PERIOD: f32 = 1.6;
    let k = t / PERIOD;
    let u = k.fract();
    let eased = u * u * (3.0 - 2.0 * u);
    (k.floor() + 0.35 * u + 0.65 * eased) * PERIOD
}

/// 1 dot: its rays' share on the shape, mean light, depth, normal.
#[derive(Clone, Copy, Default)]
struct Dot {
    cover: f32,
    lum: f32,
    depth: f32,
    normal: V,
}

/// 7x4 cells of gallery avatar I (the classic geo category) at time T for status S (0..5).
pub fn cells(i: usize, s: usize, t: f32, speed: f32) -> Vec<Cell> {
    shape_cells(geo_at(i).0, i, s, t, speed)
}

/// 7x4 cells of SHAPE (gallery slot I seeds its phase) at time T for status S (0..5).
pub fn shape_cells(shape: Shape, i: usize, s: usize, t: f32, speed: f32) -> Vec<Cell> {
    let status = STATUSES[s];
    let t = t * speed;
    let moving = matches!(status, Status::Working | Status::Thinking | Status::Idle);
    let (view, opts) = geo_view(shape, status, if moving { hold(t) } else { t }, i as f32 * 1.7, 0);
    let breath = if status == Status::Thinking { 0.85 + 0.15 * (t * 1.3).sin() } else { 1.0 };
    let dots = sample(&view, opts.floor, opts.gain * breath);
    let trail = view.t;
    let on = lit(&dots);
    let mut out = Vec::with_capacity(DW * DH / 8);
    const BIT: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    for cy in 0..DH / 4 {
        for cx in 0..DW / 2 {
            let (mut bits, mut sum, mut count) = (0u32, 0.0, 0);
            for dy in 0..4 {
                for dx in 0..2 {
                    let at = (cy * 4 + dy) * DW + cx * 2 + dx;
                    if on[at] {
                        bits |= BIT[dy][dx];
                        sum += dots[at].lum;
                        count += 1;
                    }
                }
            }
            if bits == 0 {
                out.push(Cell::BLANK);
                continue;
            }
            let px = Px { hit: true, lum: 0.35 + 0.65 * sum / count as f32, ..Px::default() };
            out.push(Cell { ch: char::from_u32(0x2800 + bits).unwrap_or(' '), fg: color(opts.tint, &px), bg: None });
        }
    }
    overlay(&mut out, &view, trail, opts.tint);
    out
}

/// The dots of VIEW, SUB x SUB rays each. FLOOR: the lowest light of a hit, GAIN: a multiplier.
fn sample(view: &crate::avatar::sdf::View, floor: f32, gain: f32) -> Vec<Dot> {
    let (w, h) = (DW as f32 / 2.0, DH as f32 / 4.0);
    let mut out = vec![Dot::default(); DW * DH];
    for y in 0..DH {
        for x in 0..DW {
            let mut dot = Dot::default();
            let mut hits = 0;
            for sy in 0..SUB {
                for sx in 0..SUB {
                    let fx = (x as f32 + (sx as f32 + 0.5) / SUB as f32) / 2.0;
                    let fy = (y as f32 + (sy as f32 + 0.5) / SUB as f32) / 4.0;
                    let px = view.sample((fx - w / 2.0) / h, 1.0 - 2.0 * fy / h);
                    if !px.hit {
                        continue;
                    }
                    hits += 1;
                    dot.lum += ((floor + (1.0 - floor) * px.lum) * gain).clamp(0.0, 1.0);
                    dot.depth += px.depth;
                    dot.normal = dot.normal + px.n;
                }
            }
            if hits > 0 {
                let k = 1.0 / hits as f32;
                dot = Dot { cover: hits as f32 / (SUB * SUB) as f32, lum: dot.lum * k, depth: dot.depth * k, normal: dot.normal.norm() };
            }
            out[y * DW + x] = dot;
        }
    }
    out
}

/// Dot on: a dot at least half on the shape, lit if it is a thin part or a border (a bar, an
/// edge: drawn whole, so it holds while it moves); inside a face (4 neighbors on the shape too)
/// dithered by light, as before.
fn lit(dots: &[Dot]) -> Vec<bool> {
    let solid = |x: i32, y: i32| x >= 0 && y >= 0 && (x as usize) < DW && (y as usize) < DH && dots[y as usize * DW + x as usize].cover >= 0.5;
    let mut out = vec![false; DW * DH];
    for y in 0..DH as i32 {
        for x in 0..DW as i32 {
            if !solid(x, y) {
                continue;
            }
            let inside = solid(x + 1, y) && solid(x - 1, y) && solid(x, y + 1) && solid(x, y - 1);
            let dot = dots[y as usize * DW + x as usize];
            out[y as usize * DW + x as usize] = !inside || dot.lum > bayer(x as usize, y as usize);
        }
    }
    out
}

/// The star points of VIEW's shape at time T (galaxies' trails) as single dots over CELLS.
pub fn overlay(cells: &mut [Cell], view: &crate::avatar::sdf::View, t: f32, tint: crate::avatar::glyph::Tint) {
    let Shape::Geo(i) = view.shape else { return };
    const BIT: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    for point in crate::avatar::geo::all()[i as usize].trail(t) {
        let (u, v) = view.project(point);
        let (x, y) = ((8.0 * u + 7.0).floor(), (8.0 * (1.0 - v)).floor());
        if !(0.0..DW as f32).contains(&x) || !(0.0..DH as f32).contains(&y) {
            continue;
        }
        let (x, y) = (x as usize, y as usize);
        let cell = &mut cells[(y / 4) * (DW / 2) + x / 2];
        // a blank cell holds ' ', not U+2800
        let bits = if ('\u{2800}'..='\u{28FF}').contains(&cell.ch) { cell.ch as u32 - 0x2800 } else { 0 };
        if bits == 0 {
            // a star alone in its cell: dim
            cell.fg = color(tint, &Px { hit: true, lum: 0.4, ..Px::default() });
        }
        cell.ch = char::from_u32(0x2800 + (bits | BIT[y % 4][x % 2])).unwrap_or(' ');
    }
}
