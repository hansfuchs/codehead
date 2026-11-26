//! Monolith: flat stones as on the website (its stone: slab, sloped front, 3/4), each with every
//! regi eye pattern. 0 float, 0 turn: only the eyes play.

use super::{Art, Sprite, sprite};
use crate::glyph::{CORAL, INK, MUTED, mix};
use crate::regi::PATTERNS;

const SLAB: Art = [
    "..###########.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#....E....#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..###########.",
];

/// The website's stone: front face, top and side face in 3/4.
const SLOPED: Art = [
    "....#########.",
    "...#........#.",
    "..##########.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#....E...#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..#........#.#",
    "..##########..",
];

const GABLE: Art = [
    ".......#......",
    ".....##.##....",
    "...##.....##..",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#....E....#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..###########.",
];

const TAPER: Art = [
    "....#######...",
    "....#.....#...",
    "....#.....#...",
    "...#.......#..",
    "...#.......#..",
    "...#.......#..",
    "...#.......#..",
    "...#.......#..",
    "...#...E...#..",
    "...#.......#..",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..#.........#.",
    "..###########.",
];

const PEBBLE: Art = [
    ".....#####....",
    "...##.....##..",
    "..#.........#.",
    ".#...........#",
    ".#...........#",
    ".#...........#",
    ".#...........#",
    ".#...........#",
    ".#.....E.....#",
    ".#...........#",
    ".#...........#",
    ".#...........#",
    ".#...........#",
    "..#.........#.",
    "...##.....##..",
    ".....#####....",
];

const BODIES: [(&str, &str, &[Art]); 5] = [
    ("sloped", "the website's stone: slab, sloped front, 3/4", &[SLOPED]),
    ("slab", "slab, front", &[SLAB]),
    ("gable", "stele, gable top", &[GABLE]),
    ("taper", "slab, tapering up", &[TAPER]),
    ("pebble", "rounded stone", &[PEBBLE]),
];

fn catalog() -> Vec<Sprite> {
    let mut out = Vec::new();
    for (bi, &(name, about, frames)) in BODIES.iter().enumerate() {
        for (pi, &pat) in PATTERNS.iter().enumerate() {
            let mut sp = sprite(name, about, frames, bi * PATTERNS.len() + pi);
            sp.work = &[(0, 1.0, 0)];
            sp.idle = &[(0, 1.0, 0)];
            sp.colors = (mix(MUTED, INK, 0.4), CORAL, CORAL);
            sp.pattern = Some(pat);
            out.push(sp);
        }
    }
    out
}

pub fn all() -> &'static [Sprite] {
    static ALL: std::sync::OnceLock<Vec<Sprite>> = std::sync::OnceLock::new();
    ALL.get_or_init(catalog)
}
