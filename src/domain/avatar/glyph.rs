use super::sdf::{EYE, Px, View};

pub(crate) type Rgb = (u8, u8, u8);

pub(crate) const BG: Rgb = (21, 7, 0);
pub(crate) const INK: Rgb = (227, 210, 190);
pub(crate) const CORAL: Rgb = (255, 117, 101);
pub(crate) const MUTED: Rgb = (150, 124, 104);
pub(crate) const WARN: Rgb = (224, 170, 60);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Cell {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Option<Rgb>,
}

impl Cell {
    pub(crate) const BLANK: Cell = Cell {
        ch: ' ',
        fg: INK,
        bg: None,
    };
}

pub(crate) fn mix(from: Rgb, to: Rgb, amount: f32) -> Rgb {
    let clamped = amount.clamp(0.0, 1.0);
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * clamped).round() as u8;

    (channel(from.0, to.0), channel(from.1, to.1), channel(from.2, to.2))
}

/// Color of a lit value: ink, or shades of TINT (blocked: the warn yellow); an eye coral.
pub(crate) fn color(px: &Px, tint: Option<Rgb>) -> Rgb {
    if px.mat == EYE {
        return mix(BG, CORAL, 0.25 + 0.75 * px.lum);
    }

    let lit = px.lum.powf(0.8);

    match tint {
        Some(shade) => mix(mix(BG, shade, 0.3), shade, lit),
        None => mix((70, 42, 30), INK, lit),
    }
}

pub(crate) const BAYER4: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

/// Bayer threshold of dot (X, Y), 0..1.
pub(crate) fn bayer(x: usize, y: usize) -> f32 {
    (BAYER4[y % 4][x % 4] + 0.5) / 16.0
}

/// Options per render.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Opts {
    /// Lit value multiplier: fades, dissolves.
    pub gain: f32,
    /// Lowest lit value of a hit: tiny renders keep their silhouette.
    pub floor: f32,
    /// Shape mode: fold between neighbor normals that cuts a gap (1 - cos), 0 = off.
    pub crease: f32,
    /// The color the shape takes (None: ink; blocked: the warn yellow).
    pub tint: Option<Rgb>,
}

impl Opts {
    pub(crate) fn new() -> Opts {
        Opts {
            gain: 1.0,
            floor: 0.0,
            crease: 0.15,
            tint: None,
        }
    }
}

#[path = "glyph_shapes.rs"]
mod glyph_shapes;
pub(crate) use glyph_shapes::*;
