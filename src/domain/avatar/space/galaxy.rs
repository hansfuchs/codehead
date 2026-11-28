//! Galaxies: 7 types, each a disk turning in place, and the sparse stars that trail off the ends
//! of their arms.

use super::super::kit::{ellipsoid, len2, seg};
use super::super::regi::hash;
use super::super::sdf::Vector;
use std::f32::consts::{FRAC_PI_2, TAU};

/// What a galaxy has beside its disk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Extra {
    Plain,
    /// A dust lane in the disk's mid plane, cut through the near half (a sombrero).
    Lane,
    /// A ring around the core.
    Ring,
    /// A small galaxy at the end of an arm (a whirlpool).
    Companion,
}

/// A galaxy: its disk tilted toward the camera by TILT (0: face on, 1.57: edge on), ARMS spiral
/// arms winding by WIND, star knots along them, a BULGE, a BAR of that radius (0: none).
struct Shape {
    name: &'static str,
    tilt: f32,
    arms: f32,
    wind: f32,
    bulge: f32,
    bar: f32,
    extra: Extra,
}

const fn spiral(name: &'static str, tilt: f32, arms: f32, wind: f32, bulge: f32) -> Shape {
    Shape {
        name,
        tilt,
        arms,
        wind,
        bulge,
        bar: 0.0,
        extra: Extra::Plain,
    }
}

const GALAXIES: [Shape; 7] = [
    spiral("grand design spiral", 0.35, 2.0, 2.4, 0.34),
    Shape {
        bar: 0.55,
        ..spiral("barred spiral", 0.3, 2.0, 2.0, 0.3)
    },
    spiral("flocculent spiral", 0.45, 4.0, 3.2, 0.28),
    spiral("andromeda, inclined", 0.85, 2.0, 2.6, 0.36),
    Shape {
        extra: Extra::Lane,
        ..spiral("sombrero", 1.2, 0.0, 0.0, 0.5)
    },
    Shape {
        extra: Extra::Companion,
        ..spiral("whirlpool and companion", 0.3, 2.0, 2.2, 0.32)
    },
    Shape {
        extra: Extra::Ring,
        ..spiral("ring galaxy", 0.55, 0.0, 0.0, 0.24)
    },
];

fn galaxy(kind: u8) -> &'static Shape {
    &GALAXIES[usize::from(kind) % GALAXIES.len()]
}

pub(super) fn name(kind: u8) -> &'static str {
    galaxy(kind).name
}

/// The spiral disk: raised arms broken into star knots, the bar, gaps between the arms.
fn disk(local: Vector, time: f32, shape: &Shape) -> f32 {
    let radius = len2(local.0, local.2);
    let angle = local.2.atan2(local.0) + time * 0.35;
    let falloff = (1.0 - radius / 1.1).max(0.0);
    let arm = (shape.arms * angle - shape.wind * radius.max(0.05).ln()).cos().max(0.0);
    let knots = 0.65 + 0.35 * (radius * 15.0 + angle * 3.0).sin();

    // the bar: a band through the middle, turning with the arms
    let turn = -time * 0.35;
    let across = (local.2 * turn.cos() - local.0 * turn.sin()).abs();

    let bar = if radius < shape.bar {
        (1.0 - across / 0.14).max(0.0)
    } else {
        0.0
    };

    let raised = (arm * knots).max(bar);
    let height = 0.03 + 0.24 * raised * falloff;
    let core = (0.4 - radius).max(0.0) * 3.0;

    (local.1.abs() - height).max(radius - 1.1).max(0.18 - raised.max(core)) * 0.5
}

pub(super) fn dist(kind: u8, point: Vector, time: f32) -> f32 {
    let shape = galaxy(kind);

    // the disk in the xz plane, its normal tilted from the camera's axis (+z) by TILT
    let local = point.rot_x(FRAC_PI_2 - shape.tilt);
    let radius = len2(local.0, local.2);

    let arms = if shape.arms > 0.0 || shape.bar > 0.0 {
        disk(local, time, shape)
    } else {
        f32::MAX
    };

    let bulge = ellipsoid(local, Vector(shape.bulge, shape.bulge * 0.72, shape.bulge));

    match shape.extra {
        Extra::Plain => arms.min(bulge),
        Extra::Lane => {
            // a wide thin disk of dust; the dark lane: its mid plane cut out of the near half
            let dust = (local.1.abs() - 0.17).max(radius - 1.15);

            arms.min(dust).min(bulge).max(-(local.1.abs() - 0.065).max(-point.2))
        }
        Extra::Ring => {
            let knot = 0.03 * ((local.2.atan2(local.0) + time * 0.35) * 9.0).sin();

            arms.min(len2(radius - 0.8, local.1 * 1.6) - 0.12 - knot).min(bulge)
        }
        Extra::Companion => {
            let center = Vector(0.95, 0.0, 0.35);
            let bridge = seg(local, Vector(0.75, 0.0, 0.1), center) - 0.06;

            arms.min(bulge).min((local - center).len() - 0.2).min(bridge)
        }
    }
}

/// The arms' continuation from radius 0.8 to 1.3, every 0.075, ~1/3 of the points left out (by a
/// hash, fixed per point: 0 flicker), a little scatter across the arm; the disk turned by TURN,
/// tilted by TILT about x (the inverse of the galaxy's own tilt).
fn arm_points(arms: f32, wind: f32, turn: f32, tilt: f32, seed: u64) -> Vec<Vector> {
    (0..arms as u64)
        .flat_map(|arm| (0..8u64).map(move |step| (arm, step)))
        .filter_map(|(arm, step)| {
            let radius = 0.8 + 0.075 * step as f32;
            let key = seed * 1000 + arm * 50 + step;

            // the farther out, the sparser
            if hash(key) < 0.12 + 0.06 * step as f32 {
                return None;
            }

            let angle = (wind * radius.ln() + TAU * arm as f32) / arms + turn + 0.12 * (hash(key + 7) - 0.5);
            let local = Vector(radius * angle.cos(), 0.04 * (hash(key + 3) - 0.5), radius * angle.sin());

            Some(local.rot_x(-tilt))
        })
        .collect()
}

/// A sparse halo of 10 stars, radius 0.95 to 1.25, turning slowly.
fn halo(time: f32, tilt: f32, seed: u64) -> Vec<Vector> {
    (0..10)
        .map(|i| {
            let key = seed * 100 + i;
            let angle = TAU * hash(key) - time * 0.2;
            let radius = 0.95 + 0.3 * hash(key + 1);

            Vector(radius * angle.cos(), 0.05 * (hash(key + 2) - 0.5), radius * angle.sin()).rot_x(-tilt)
        })
        .collect()
}

pub(super) fn trail(kind: u8, time: f32) -> Vec<Vector> {
    let shape = galaxy(kind);
    let tilt = FRAC_PI_2 - shape.tilt;
    let seed = u64::from(kind);

    let mut points = if shape.arms > 0.0 {
        arm_points(shape.arms, shape.wind, -time * 0.35, tilt, seed)
    } else {
        halo(time, tilt, seed)
    };

    if shape.extra == Extra::Lane {
        points.retain(|star| star.2 < 0.0 || star.1.abs() > 0.08);
    }

    points
}

/// The milky way's 2 arms (its disk flat in xz, turning at its own speed).
pub(super) fn milky_way_trail(time: f32) -> Vec<Vector> {
    arm_points(2.0, 2.2, -time * 0.25, 0.0, 17)
}
