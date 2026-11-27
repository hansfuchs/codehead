//! The solid render of the geo, bio and space avatars, drawn to keep their shape while they move:
//! - 4 rays per dot (2x2): a bar thinner than the dot grid still lands on a dot
//! - thin parts and borders drawn whole (a bar, a rim: they hold while the shape moves); only
//!   the inside of a face dithered by light
//! - 0 Bayer jitter while thinking: a slow light breath instead
//! - motion with holds: the turn eases into a readable pose every 1.6 s instead of a constant spin
//! - the star points of a galaxy as single dots over it (`overlay`)

use super::glyph::{Cell, Opts, Rgb, bayer, color};
use super::sdf::{Px, Shape, Vector, View};
use super::{Status, geo, geo_view};

const DOTS_WIDE: usize = 14;
const DOTS_HIGH: usize = 16;
/// Rays per dot, per axis.
const RAYS: usize = 2;
const DOT_BITS: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];

/// Time with holds: the motion runs, then eases into a pause, every 1.6 s (0 seam: at each
/// boundary the eased time meets the next period's start).
fn hold(time: f32) -> f32 {
    const PERIOD: f32 = 1.6;
    let periods = time / PERIOD;
    let share = periods.fract();
    let eased = share * share * (3.0 - 2.0 * share);

    (periods.floor() + 0.35 * share + 0.65 * eased) * PERIOD
}

/// 1 dot: its rays' share on the shape, the mean light.
#[derive(Clone, Copy, Default)]
struct Dot {
    cover: f32,
    lum: f32,
}

/// 7x4 cells of SHAPE (picker slot SLOT seeds its phase) at time TIME for STATUS.
pub(crate) fn cells(shape: Shape, slot: usize, status: Status, time: f32) -> Vec<Cell> {
    let moving = matches!(status, Status::Working | Status::Thinking | Status::Idle);
    let (view, opts) = geo_view(shape, status, if moving { hold(time) } else { time }, slot as f32 * 1.7);

    let breath = if status == Status::Thinking {
        0.85 + 0.15 * (time * 1.3).sin()
    } else {
        1.0
    };

    let dots = sample(&view, opts, breath);
    let on = lit(&dots);
    let mut out: Vec<Cell> = (0..DOTS_WIDE * DOTS_HIGH / 8)
        .map(|cell| cell_of(cell % (DOTS_WIDE / 2), cell / (DOTS_WIDE / 2), &dots, &on, opts.tint))
        .collect();

    overlay(&mut out, &view, opts.tint);

    out
}

/// Cell (COLUMN, ROW) of the lit dots ON: braille, its color by the mean light of its dots.
fn cell_of(column: usize, row: usize, dots: &[Dot], on: &[bool], tint: Option<Rgb>) -> Cell {
    let (mut bits, mut sum, mut count) = (0u32, 0.0, 0);

    for (offset, bit) in DOT_BITS.iter().flatten().enumerate() {
        let at = (row * 4 + offset / 2) * DOTS_WIDE + column * 2 + offset % 2;

        if on[at] {
            bits |= bit;
            sum += dots[at].lum;
            count += 1;
        }
    }

    if bits == 0 {
        return Cell::BLANK;
    }

    let pixel = Px {
        hit: true,
        lum: 0.35 + 0.65 * sum / count as f32,
        ..Px::default()
    };

    Cell {
        ch: char::from_u32(0x2800 + bits).unwrap_or(' '),
        fg: color(&pixel, tint),
        bg: None,
    }
}

/// The dots of VIEW, RAYS x RAYS each, lit by OPTS (floor, gain) and BREATH.
fn sample(view: &View, opts: Opts, breath: f32) -> Vec<Dot> {
    (0..DOTS_WIDE * DOTS_HIGH)
        .map(|at| dot_at(view, opts, breath, at))
        .collect()
}

/// Dot AT (row by row) of VIEW.
fn dot_at(view: &View, opts: Opts, breath: f32, at: usize) -> Dot {
    let (width, height) = (DOTS_WIDE as f32 / 2.0, DOTS_HIGH as f32 / 4.0);
    let (x, y) = ((at % DOTS_WIDE) as f32, (at / DOTS_WIDE) as f32);
    let (mut hits, mut lum) = (0, 0.0);

    for ray in 0..RAYS * RAYS {
        let cell_x = f32::midpoint(x, ((ray % RAYS) as f32 + 0.5) / RAYS as f32);
        let cell_y = (y + ((ray / RAYS) as f32 + 0.5) / RAYS as f32) / 4.0;
        let px = view.sample((cell_x - width / 2.0) / height, 1.0 - 2.0 * cell_y / height);

        if px.hit {
            hits += 1;
            lum += ((opts.floor + (1.0 - opts.floor) * px.lum) * opts.gain * breath).clamp(0.0, 1.0);
        }
    }

    if hits == 0 {
        return Dot::default();
    }

    Dot {
        cover: hits as f32 / (RAYS * RAYS) as f32,
        lum: lum / hits as f32,
    }
}

/// Dot on: a dot at least half on the shape, lit if it is a thin part or a border (a bar, an
/// edge: drawn whole, so it holds while it moves); inside a face (4 neighbors on the shape too)
/// dithered by light.
fn lit(dots: &[Dot]) -> Vec<bool> {
    let solid = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as usize) < DOTS_WIDE
            && (y as usize) < DOTS_HIGH
            && dots[y as usize * DOTS_WIDE + x as usize].cover >= 0.5
    };

    (0..DOTS_WIDE * DOTS_HIGH)
        .map(|at| {
            let (x, y) = ((at % DOTS_WIDE) as i32, (at / DOTS_WIDE) as i32);

            if !solid(x, y) {
                return false;
            }

            let inside = solid(x + 1, y) && solid(x - 1, y) && solid(x, y + 1) && solid(x, y - 1);

            !inside || dots[at].lum > bayer(x as usize, y as usize)
        })
        .collect()
}

/// The star points of VIEW's shape at its time (galaxies' trails) as single dots over CELLS; a
/// star alone in its cell dim.
pub(crate) fn overlay(cells: &mut [Cell], view: &View, tint: Option<Rgb>) {
    let Shape::Geo(index) = view.shape else {
        return;
    };

    for star in geo::all()[usize::from(index)].trail(view.time) {
        star_dot(cells, view, star, tint);
    }
}

fn star_dot(cells: &mut [Cell], view: &View, star: Vector, tint: Option<Rgb>) {
    let (screen_x, screen_y) = view.project(star);
    let (x, y) = ((8.0 * screen_x + 7.0).floor(), (8.0 * (1.0 - screen_y)).floor());

    if !(0.0..DOTS_WIDE as f32).contains(&x) || !(0.0..DOTS_HIGH as f32).contains(&y) {
        return;
    }

    let (x, y) = (x as usize, y as usize);
    let cell = &mut cells[(y / 4) * (DOTS_WIDE / 2) + x / 2];

    // a blank cell holds ' ', not U+2800
    let bits = if ('\u{2800}'..='\u{28FF}').contains(&cell.ch) {
        cell.ch as u32 - 0x2800
    } else {
        0
    };

    if bits == 0 {
        cell.fg = color(
            &Px {
                hit: true,
                lum: 0.4,
                ..Px::default()
            },
            tint,
        );
    }

    cell.ch = char::from_u32(0x2800 + (bits | DOT_BITS[y % 4][x % 2])).unwrap_or(' ');
}
