//! Math and object bases of the geo family: Möbius strip, trefoil knot, tesseract, Borromean
//! rings, hourglass, quartz cluster. Tubes ≥ 0.1 thick: 1 dot of a 7x4 avatar still catches them.

use super::kit::{closed_path, len2, sector, seg};
use super::sdf::Vector;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Math {
    Mobius,
    Trefoil,
    Tesseract,
    Borromean,
    Hourglass,
    Quartz,
}

impl Math {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Math::Mobius => "möbius strip",
            Math::Trefoil => "trefoil knot",
            Math::Tesseract => "tesseract",
            Math::Borromean => "borromean rings",
            Math::Hourglass => "hourglass",
            Math::Quartz => "quartz cluster",
        }
    }

    /// Distance at POINT, time TIME.
    pub(crate) fn dist(self, point: Vector, time: f32) -> f32 {
        match self {
            Math::Mobius => mobius(point),
            Math::Trefoil => closed_path(point, trefoil()) - 0.13,
            Math::Tesseract => tesseract(point, time),
            Math::Borromean => borromean(point),
            Math::Hourglass => hourglass(point, time),
            Math::Quartz => quartz(point),
        }
    }
}

/// A band around y whose cross section turns a half turn on the way round.
fn mobius(point: Vector) -> f32 {
    let radius = len2(point.0, point.2);
    let half = point.2.atan2(point.0) / 2.0;
    let (out, up) = (radius - 0.66, point.1);
    let (across, thick) = (out * half.cos() + up * half.sin(), -out * half.sin() + up * half.cos());
    let (wide, flat) = (across.abs() - 0.4, thick.abs() - 0.1);

    (len2(wide.max(0.0), flat.max(0.0)) + wide.max(flat).min(0.0)) * 0.7
}

/// The trefoil, a (2, 3) torus knot, as 48 points of a closed path.
fn trefoil() -> &'static [Vector] {
    static PATH: std::sync::OnceLock<Vec<Vector>> = std::sync::OnceLock::new();

    PATH.get_or_init(|| {
        (0..48)
            .map(|i| {
                let along = TAU * i as f32 / 48.0;
                let radius = 0.62 + 0.3 * (3.0 * along).cos();

                Vector(
                    radius * (2.0 * along).cos(),
                    0.3 * (3.0 * along).sin(),
                    radius * (2.0 * along).sin(),
                )
            })
            .collect()
    })
}

/// The 12 edges of a cube of half size SIZE, as tubes, folded into 1 octant.
fn cube_edges(point: Vector, size: f32) -> f32 {
    let folded = point.abs();
    let free = [
        Vector(size, size, folded.2.min(size)),
        Vector(size, folded.1.min(size), size),
        Vector(folded.0.min(size), size, size),
    ];

    free.iter()
        .map(|nearest| (folded - *nearest).len() - 0.07)
        .fold(f32::MAX, f32::min)
}

/// 2 nested cubes and their struts; the 4d turn: the inner swells out while the outer shrinks.
fn tesseract(point: Vector, time: f32) -> f32 {
    let turn = 0.5 + 0.5 * (time * 0.8).sin();
    let (outer, inner) = (0.82 - 0.22 * turn, 0.4 + 0.22 * turn);
    let struts = seg(point.abs(), Vector(inner, inner, inner), Vector(outer, outer, outer)) - 0.06;

    cube_edges(point, outer).min(cube_edges(point, inner)).min(struts)
}

/// 3 elliptic rings, each in its own axis plane.
fn borromean(point: Vector) -> f32 {
    let ring = |local: Vector| (len2(len2(local.0, local.2 / 0.5) - 0.95, local.1) - 0.09) * 0.5;

    ring(point)
        .min(ring(Vector(point.1, point.2, point.0)))
        .min(ring(Vector(point.2, point.0, point.1)))
}

/// A glass, caps and posts; the sand drains into the bottom bulb and back (a cosine: 0 seam).
fn hourglass(point: Vector, time: f32) -> f32 {
    let across = len2(point.0, point.2);
    let glass = (across - (0.1 + 0.6 * (point.1.abs() / 0.8).powf(0.8))).max(point.1.abs() - 0.8) * 0.7;
    let shell = glass.abs() - 0.04;
    let fill = 0.5 - 0.5 * (time * 0.8).cos();
    let top = glass.max(point.1 - 0.8 + 0.8 * fill).max(-point.1);
    let bottom = glass.max(point.1 + 0.8 - 0.8 * fill);
    let caps = (across - 0.82).max((point.1.abs() - 0.9).abs() - 0.07);
    let posts = len2(point.0.abs() - 0.62, point.2.abs() - 0.36).max(point.1.abs() - 0.9) - 0.05;

    shell.min(top.min(bottom)).min(caps).min(posts)
}

/// 1 hexagonal crystal along y, its tip at HEIGHT.
fn crystal(local: Vector, height: f32) -> f32 {
    let side = sector(local, 6.0).0 - 0.17;

    side.max(side + (local.1 - height) * 0.6).max(-local.1)
}

/// 5 crystals of different heights and tilts on a rock.
fn quartz(point: Vector) -> f32 {
    const CRYSTALS: [(f32, f32, f32); 5] = [
        (0.0, 0.0, 1.4),
        (0.55, 0.4, 1.0),
        (-0.5, 1.9, 0.9),
        (0.4, 3.6, 0.75),
        (-0.35, 5.0, 0.7),
    ];

    let rock = Vector(point.0, (point.1 + 0.85) / 0.5, point.2).len() * 0.5 - 0.3;

    CRYSTALS.iter().fold(rock, |nearest, &(tilt, turn, height)| {
        let local = (point - Vector(0.0, -0.8, 0.0)).rot_y(turn).rot_z(tilt);

        nearest.min(crystal(local, height) * 0.8)
    })
}
