//! Monolith: the website's stone (slab, sloped top, seen at an angle) in 10 cuts. The front face
//! a dense stipple, the side face very sparse dots (the 3d), the top a slope with a rounded
//! corner. 0 float, 0 turn: only the regi eye pattern plays, cleared out of the stone.

use super::{Frame, Kind, Sprite, sprite};
use crate::glyph::Rgb;
use crate::regi::Pattern;

/// 1 cut of the stone.
struct Stone {
    name: &'static str,
    about: &'static str,
    /// Front face: left and right edge at the bottom (dots).
    front: (f32, f32),
    /// Top edge: y at the left, at the right of the front face.
    top: (f32, f32),
    /// Side face: dots wide (< 0: on the left, > 0: on the right).
    side: f32,
    /// x shift per dot up (a lean), the bottom row (a stone half in the ground: < 15).
    lean: f32,
    bottom: f32,
    /// Front tone, eye pattern center (dots), pattern.
    tone: f32,
    eyes: (i32, i32),
    pattern: Pattern,
}

const STONES: [Stone; 10] = [
    Stone { name: "website", about: "the website's stone: side face left, top sloping right", front: (4.0, 12.0), top: (0.0, 2.0), side: -3.0, lean: 0.0, bottom: 15.0, tone: 0.5, eyes: (8, 5), pattern: Pattern::Ice },
    Stone { name: "mirrored", about: "side face right, top sloping left", front: (1.0, 9.0), top: (2.0, 0.0), side: 3.0, lean: 0.0, bottom: 15.0, tone: 0.5, eyes: (5, 5), pattern: Pattern::Rock },
    Stone { name: "turned", about: "further turned: a wide side face, a narrow front", front: (6.0, 12.0), top: (1.0, 2.0), side: -5.0, lean: 0.0, bottom: 15.0, tone: 0.55, eyes: (9, 6), pattern: Pattern::Center },
    Stone { name: "head on", about: "front only, a sliver of side", front: (2.0, 11.0), top: (1.0, 2.0), side: -1.0, lean: 0.0, bottom: 15.0, tone: 0.5, eyes: (7, 6), pattern: Pattern::Steel },
    Stone { name: "tall", about: "narrow and tall, steep slope", front: (5.0, 11.0), top: (0.0, 3.0), side: -3.0, lean: 0.0, bottom: 15.0, tone: 0.55, eyes: (8, 6), pattern: Pattern::Columns },
    Stone { name: "squat", about: "broad, low, flat top", front: (3.0, 13.0), top: (5.0, 5.0), side: -2.0, lean: 0.0, bottom: 15.0, tone: 0.45, eyes: (8, 10), pattern: Pattern::Bar },
    Stone { name: "leaning", about: "leans to the right", front: (3.0, 10.0), top: (1.0, 2.0), side: -2.0, lean: 0.12, bottom: 15.0, tone: 0.5, eyes: (8, 6), pattern: Pattern::Tee },
    Stone { name: "sunken", about: "half in the ground", front: (3.0, 11.0), top: (3.0, 4.0), side: -3.0, lean: 0.0, bottom: 13.0, tone: 0.5, eyes: (7, 8), pattern: Pattern::Vee },
    Stone { name: "dark", about: "a darker stone, the eyes brighter by contrast", front: (4.0, 12.0), top: (0.0, 2.0), side: -3.0, lean: 0.0, bottom: 15.0, tone: 0.32, eyes: (8, 5), pattern: Pattern::Cross4 },
    Stone { name: "pale", about: "a near solid stone", front: (4.0, 12.0), top: (0.0, 2.0), side: -3.0, lean: 0.0, bottom: 15.0, tone: 0.72, eyes: (8, 6), pattern: Pattern::InvCross },
];

/// The stone's edges at row Y: left, right of the front face.
fn edges(stone: &Stone, y: f32) -> (f32, f32) {
    let up = stone.bottom - y;
    (stone.front.0 + stone.lean * up, stone.front.1 + stone.lean * up)
}

/// The top edge at X (the slope, the far corner rounded).
fn top_at(stone: &Stone, x: f32) -> f32 {
    let (left, right) = stone.front;
    let along = ((x - left) / (right - left)).clamp(0.0, 1.0);
    let slope = stone.top.0 + (stone.top.1 - stone.top.0) * along;
    // the far corner of the slope drops off round
    let far = if stone.top.1 > stone.top.0 { along } else { 1.0 - along };
    slope + ((far - 0.75).max(0.0) * 4.0).powi(2) * 1.5
}

pub fn frame(i: usize) -> Frame {
    let stone = &STONES[i % STONES.len()];
    let mut frame = Frame::new();
    let front = |x: f32, y: f32| {
        let (left, right) = edges(stone, y);
        x >= left && x <= right && y >= top_at(stone, x) && y <= stone.bottom
    };
    let side = |x: f32, y: f32| {
        let (left, right) = edges(stone, y);
        let (from, to) = if stone.side < 0.0 { (left + stone.side, left) } else { (right, right + stone.side) };
        // the side face starts lower toward its far edge
        let far = if stone.side < 0.0 { (to - x) / -stone.side } else { (x - from) / stone.side };
        x >= from && x < to.max(from + 0.01) && !front(x, y) && y >= stone.top.0.min(stone.top.1) + 1.0 + far && y <= stone.bottom
    };
    frame.paint(side, |_, _| 0.1);
    frame.paint(front, |x, y| {
        // a faint light from the top left; the lit edge toward the side face
        let (left, right) = edges(stone, y);
        let across = (x - left) / (right - left);
        let edge = if stone.side < 0.0 { 1.0 - across } else { across };
        stone.tone + 0.08 * edge.powi(4) - 0.06 * (y / 16.0)
    });
    if stone.bottom < 15.0 {
        // the ground: 1 sparse line
        frame.paint(|_, y| (y - (stone.bottom + 1.0)).abs() < 0.5, |_, _| 0.14);
    }
    frame.pattern_at = Some(stone.eyes);
    frame
}

const STONE: Rgb = (196, 184, 170);
const VIOLET: Rgb = (150, 130, 255);

fn catalog() -> Vec<Sprite> {
    STONES
        .iter()
        .enumerate()
        .map(|(i, stone)| {
            let mut sp = sprite(stone.name, stone.about, Kind::Stone(i), (STONE, VIOLET), i);
            sp.pattern = Some(stone.pattern);
            sp
        })
        .collect()
}

pub fn all() -> &'static [Sprite] {
    static ALL: std::sync::OnceLock<Vec<Sprite>> = std::sync::OnceLock::new();
    ALL.get_or_init(catalog)
}
