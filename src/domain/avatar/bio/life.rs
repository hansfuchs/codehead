//! Bio bases: sea life, plants and fungi, organs.

use super::super::kit::{cone, cylinder, ellipsoid, len2, path, rbox, seg, smin, sphere_dirs, tubes};
use super::super::sdf::Vector;
use super::{Bio, Branch, Branches, grow};
use std::f32::consts::{PI, TAU};

pub(super) fn dist(bio: Bio, point: Vector, time: f32) -> f32 {
    match bio {
        Bio::Jellyfish => jellyfish(point, time),
        Bio::MyceliumMushroom => mushroom(point),
        Bio::Coral => tubes(point, coral()) * 0.9,
        Bio::Tardigrade => tardigrade(point, time),
        Bio::Urchin => urchin(point),
        Bio::Anemone => anemone(point, time),
        Bio::Octopus => octopus(point, time),
        Bio::Tree => tree(point),
        Bio::Leaf => leaf(point, time),
        Bio::Dandelion => dandelion(point),
        Bio::PineCone => pine_cone(point),
        Bio::Brain => brain(point),
        Bio::Heart => heart(point, time),
        Bio::LotusPod => lotus_pod(point),
        _ => honeycomb(point),
    }
}

/// A grown tree of tubes: 1 trunk from START up (or along DIRECTION).
fn grown(start: Vector, direction: Vector, length: f32, radius: f32, depth: u32, spread: f32, seed: u64) -> Branches {
    let mut out = Vec::new();

    grow(
        &mut out,
        &Branch {
            start,
            direction,
            length,
            radius,
            depth,
            spread,
            seed,
        },
    );

    out
}

fn roots() -> &'static [(Vector, Vector, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();

    NET.get_or_init(|| {
        (0..4)
            .flat_map(|i| {
                let angle = i as f32 * TAU / 4.0 + 0.4;
                let direction = Vector(angle.cos(), -0.55, angle.sin()).norm();

                grown(Vector(0.0, -0.35, 0.0), direction, 0.38, 0.06, 2, 0.5, 31 + i)
            })
            .collect()
    })
}

fn coral() -> &'static [(Vector, Vector, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();

    NET.get_or_init(|| grown(Vector(0.0, -1.1, 0.0), Vector(0.0, 1.0, 0.0), 0.75, 0.16, 3, 0.4, 5))
}

fn tree_branches() -> &'static [(Vector, Vector, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();

    NET.get_or_init(|| grown(Vector(0.0, -1.1, 0.0), Vector(0.0, 1.0, 0.0), 0.7, 0.12, 3, 0.5, 9))
}

/// A bell that beats, 6 swaying arms, frills under it.
fn jellyfish(point: Vector, time: f32) -> f32 {
    let beat = 1.0 + 0.12 * (time * 2.2).sin();
    let local = Vector(point.0 * beat, (point.1 - 0.35) / beat, point.2 * beat);
    let bell = ((local.len() - 0.68).abs() - 0.08).max(-local.1 - 0.05) / beat;

    let arms = (0..6).fold(f32::MAX, |nearest, i| {
        let angle = i as f32 * TAU / 6.0;
        let sway = 0.12 * (point.1 * 4.0 + time * 2.0 + i as f32).sin();
        let arm =
            len2(point.0 - 0.5 * angle.cos() - sway, point.2 - 0.5 * angle.sin()).max((point.1 + 0.4).abs() - 0.75);

        nearest.min(arm - 0.05)
    });

    let frills = len2(point.0 + 0.08 * (point.1 * 5.0 + time).sin(), point.2).max((point.1 + 0.15).abs() - 0.5) - 0.12;

    bell.min(arms).min(frills)
}

/// A cap on a stem, roots of mycelium below.
fn mushroom(point: Vector) -> f32 {
    let cap = ellipsoid(point - Vector(0.0, 0.45, 0.0), Vector(0.62, 0.34, 0.62)).max(0.38 - point.1);
    let stem = cylinder(point - Vector(0.0, 0.05, 0.0), 0.14, 0.4);

    cap.min(stem).min(tubes(point, roots()))
}

/// A barrel body, a head, 8 stubby legs that step.
fn tardigrade(point: Vector, time: f32) -> f32 {
    let body = ellipsoid(point - Vector(0.0, 0.1, 0.0), Vector(1.0, 0.4, 0.45));
    let head = ellipsoid(point - Vector(0.95, 0.12, 0.0), Vector(0.25, 0.27, 0.27));

    let legs = (0..8).fold(f32::MAX, |nearest, leg| {
        let pair = (leg / 2) as f32;
        let side = if leg % 2 == 0 { -1.0 } else { 1.0 };
        let x = -0.66 + pair * 0.44;
        let step = 0.08 * (time * 4.0 + pair * 1.6).sin();
        let hip = Vector(x, -0.05, side * 0.25);

        nearest.min(seg(point, hip, Vector(x + step, -0.5, side * 0.32)) - 0.11)
    });

    smin(body, head, 0.1).min(legs)
}

/// A ball, 26 long spines.
fn urchin(point: Vector) -> f32 {
    sphere_dirs(26).into_iter().fold(point.len() - 0.45, |nearest, dir| {
        nearest.min(seg(point, dir * 0.4, dir * 1.12) - 0.045)
    })
}

/// A column, a disk, 10 tentacles that sway.
fn anemone(point: Vector, time: f32) -> f32 {
    let column = cylinder(point - Vector(0.0, -0.55, 0.0), 0.36, 0.4);
    let disk = cylinder(point - Vector(0.0, -0.13, 0.0), 0.5, 0.05);

    let arms = (0..10).fold(f32::MAX, |nearest, i| {
        let angle = i as f32 * TAU / 10.0;
        let sway = 0.12 * (time * 1.8 + i as f32).sin();
        let base = Vector(0.42 * angle.cos(), -0.1, 0.42 * angle.sin());
        let tip = Vector(0.75 * angle.cos() + sway, 0.8, 0.75 * angle.sin());

        nearest.min(seg(point, base, tip) - 0.06)
    });

    column.min(disk).min(arms)
}

/// 1 curling arm of 8.
fn octopus_arm(point: Vector, time: f32, arm: usize) -> f32 {
    let angle = arm as f32 * TAU / 8.0;

    let points: Vec<Vector> = (0..7)
        .map(|i| {
            let along = i as f32 / 6.0;
            let curl = along * 2.2 + 0.4 * (time * 1.6 + arm as f32).sin();
            let reach = 0.25 + 0.6 * along;
            let turn = angle + curl * 0.3;

            Vector(
                reach * turn.cos(),
                0.05 - along * 0.95 + 0.25 * along * along * curl.sin(),
                reach * turn.sin(),
            )
        })
        .collect();

    path(point, &points) - 0.07
}

/// A head, 8 curling arms.
fn octopus(point: Vector, time: f32) -> f32 {
    let head = ellipsoid(point - Vector(0.0, 0.45, 0.0), Vector(0.42, 0.5, 0.42));
    let arms = (0..8).fold(f32::MAX, |nearest, arm| nearest.min(octopus_arm(point, time, arm)));

    smin(head, arms, 0.12)
}

/// A trunk, branches, a ball of leaves on each twig.
fn tree(point: Vector) -> f32 {
    let canopy = tree_branches()
        .iter()
        .filter(|branch| branch.2 < 0.06)
        .map(|(_, end, _)| (point - *end).len() - 0.2)
        .fold(f32::MAX, f32::min);

    tubes(point, tree_branches()).min(canopy)
}

/// A blade with a rib and a stalk, curled, it stirs.
fn leaf(point: Vector, time: f32) -> f32 {
    let local = point.rot_z(0.5);
    let width = 0.5 * (1.0 - local.1.powi(2)).max(0.0).sqrt();
    let curl = 0.12 * (local.0 * 2.0).powi(2) + 0.05 * (time * 1.2).sin() * local.1;
    let blade = ((local.2 - curl).abs() - 0.05)
        .max(local.0.abs() - width)
        .max(local.1.abs() - 1.0);
    let stalk = seg(local, Vector(0.0, -1.0, 0.0), Vector(0.0, -1.2, 0.0)) - 0.05;
    let rib = seg(local, Vector(0.0, -1.0, 0.0), Vector(0.0, 0.9, 0.0)) - 0.06;

    blade.min(stalk).min(rib) * 0.8
}

/// A stem, a ball of 18 seeds on fine stalks.
fn dandelion(point: Vector) -> f32 {
    let stem = seg(point, Vector(0.0, -1.15, 0.0), Vector(0.0, 0.0, 0.0)) - 0.05;

    sphere_dirs(18)
        .into_iter()
        .fold((point.len() - 0.14).min(stem), |nearest, dir| {
            let stalk = seg(point, dir * 0.12, dir * 0.78) - 0.025;

            nearest.min(stalk).min((point - dir * 0.85).len() - 0.11)
        })
}

/// An egg of overlapping scales on a spiral.
fn pine_cone(point: Vector) -> f32 {
    let egg = ellipsoid(point - Vector(0.0, 0.05, 0.0), Vector(0.66, 1.0, 0.66));
    let angle = point.2.atan2(point.0);
    let scales = ((angle * 5.0 + point.1 * 9.0).sin() * (angle * 5.0 - point.1 * 9.0).sin()).max(0.0) * 0.1;

    (egg + scales) * 0.8
}

/// 2 hemispheres, a deep fissure between them, folds (gyri) all over, the stem.
fn brain(point: Vector) -> f32 {
    let lobes = ellipsoid(Vector(point.0.abs() - 0.42, point.1, point.2), Vector(0.5, 0.62, 0.92));
    let folds = 0.05
        * ((point.0 * 7.0).sin() * (point.2 * 6.0 + point.1 * 4.0).sin() + (point.1 * 8.0 - point.2 * 3.0).sin()).abs();
    let stem = seg(point, Vector(0.0, -0.3, -0.2), Vector(0.0, -0.95, -0.35)) - 0.16;

    ((lobes + folds) * 0.8).max(-(point.0.abs() - 0.03)).min(stem)
}

/// Anatomical: the muscle, the aorta and the vessels on top; it beats.
fn heart(point: Vector, time: f32) -> f32 {
    let beat = 1.0 + 0.07 * (time * 5.0).sin().max(0.0).powi(4);
    let local = point * (1.0 / beat);
    let left = ellipsoid(local - Vector(-0.15, -0.15, 0.0), Vector(0.55, 0.72, 0.55));
    let right = ellipsoid(local - Vector(0.3, 0.05, 0.05), Vector(0.42, 0.55, 0.48));
    let arch = Vector(0.05, 0.85, 0.0);
    let aorta = seg(local, Vector(0.0, 0.3, 0.0), arch).min(seg(local, arch, Vector(-0.45, 0.85, 0.0))) - 0.15;
    let vessels = seg(local, Vector(0.25, 0.35, 0.1), Vector(0.6, 0.95, 0.15)) - 0.1;

    smin(left, right, 0.2).min(aorta).min(vessels) * beat
}

/// A cone, its flat top face full of seed holes, a stalk.
fn lotus_pod(point: Vector) -> f32 {
    let pod = cone(Vector(point.0, -(point.1 - 0.45), point.2), 0.85, 1.3).max(point.1 - 0.45);

    let holes = (0..7).fold(f32::MAX, |nearest, hole| {
        let center = if hole == 0 {
            Vector(0.0, 0.45, 0.0)
        } else {
            let angle = hole as f32 * TAU / 6.0;

            Vector(0.5 * angle.cos(), 0.45, 0.5 * angle.sin())
        };

        nearest.min((point - center).len() - 0.15)
    });

    let stalk = seg(point, Vector(0.0, -0.8, 0.0), Vector(0.0, -1.15, 0.0)) - 0.09;

    pod.max(-holes).min(stalk)
}

/// A slab of hexagonal cells, open toward the camera.
fn honeycomb(point: Vector) -> f32 {
    let slab = rbox(point, Vector(0.95, 0.85, 0.3));
    let (step_x, step_y) = (0.42, 0.364);
    let row = (point.1 / step_y).round();

    let shift = if (row as i32).rem_euclid(2) == 1 {
        step_x / 2.0
    } else {
        0.0
    };

    let column = ((point.0 - shift) / step_x).round();
    let (cell_x, cell_y) = (point.0 - shift - column * step_x, point.1 - row * step_y);
    let width = TAU / 6.0;
    let angle = cell_y.atan2(cell_x).rem_euclid(width) - width / 2.0 + PI / 6.0;
    let cell = len2(cell_x, cell_y) * angle.cos() - 0.15;

    slab.max(-(cell.max(-(point.2 - 0.05))))
}
