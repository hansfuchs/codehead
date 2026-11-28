//! Bio bases: microbes, cells, molecules.

use super::super::kit::{cylinder, ellipsoid, icosa, icosa_dirs, len2, path, seg, smin, sphere_dirs, torus, tubes};
use super::super::regi::hash;
use super::super::sdf::Vector;
use super::{Branch, Branches, grow};
use std::f32::consts::TAU;

/// Upright, it turns about its own axis: the strands travel up. WIND: turns per unit of height.
pub(super) fn dna(point: Vector, time: f32, wind: f32) -> f32 {
    let angle = point.1 * wind + time * 2.2;
    let (across, deep) = (angle.cos() * 0.48, angle.sin() * 0.48);
    let strand = len2(point.0 - across, point.2 - deep).min(len2(point.0 + across, point.2 + deep)) * 0.62 - 0.11;

    // the rungs: 1 per step, a bar through the axis between the 2 strands
    let height = (point.1 / 0.3).round() * 0.3;
    let rung_angle = height * wind + time * 2.2;
    let end = Vector(rung_angle.cos() * 0.48, height, rung_angle.sin() * 0.48);
    let rung = seg(point, end, Vector(-end.0, height, -end.2)) - 0.06;

    strand.min(rung).max(point.1.abs() - 1.05)
}

/// A ball with 12 spikes, a knob on each.
pub(super) fn virus(point: Vector) -> f32 {
    icosa_dirs().iter().fold(point.len() - 0.58, |nearest, dir| {
        let spike = seg(point, *dir * 0.5, *dir * 0.88) - 0.06;

        nearest.min(spike).min((point - *dir * 0.92).len() - 0.12)
    })
}

/// An icosahedral head, a tail with a collar, a base plate, 6 bent legs.
pub(super) fn phage(point: Vector) -> f32 {
    let across = len2(point.0, point.2);
    let head = icosa(point - Vector(0.0, 0.55, 0.0), 0.36);
    let tail = (across - 0.1).max((point.1 + 0.2).abs() - 0.38);
    let collar = (across - 0.2).max((point.1 - 0.17).abs() - 0.05);
    let plate = (across - 0.24).max((point.1 + 0.6).abs() - 0.05);

    let legs = (0..6).fold(f32::MAX, |nearest, i| {
        let (cos, sin) = ((i as f32 * TAU / 6.0).cos(), (i as f32 * TAU / 6.0).sin());
        let knee = Vector(cos * 0.62, -0.5, sin * 0.62);
        let upper = seg(point, Vector(cos * 0.2, -0.6, sin * 0.2), knee);

        nearest
            .min(upper)
            .min(seg(point, knee, Vector(cos * 0.85, -1.08, sin * 0.85)))
    });

    head.min(tail).min(collar).min(plate).min(legs - 0.05)
}

/// 2 cells that part and merge again.
pub(super) fn mitosis(point: Vector, time: f32) -> f32 {
    let split = 0.08 + 0.42 * (0.5 + 0.5 * (time * 0.9).sin());
    let center = Vector(split, 0.0, 0.0);
    let radius = 0.62 - 0.12 * (split - 0.08) / 0.42;

    smin((point - center).len() - radius, (point + center).len() - radius, 0.3)
}

/// The neuron: soma at the origin, branch segments (start, end).
const NEURON: [(Vector, Vector); 9] = [
    (Vector(0.0, 0.0, 0.0), Vector(-0.55, 0.55, 0.1)),
    (Vector(-0.55, 0.55, 0.1), Vector(-0.95, 0.6, 0.3)),
    (Vector(-0.55, 0.55, 0.1), Vector(-0.6, 1.0, -0.1)),
    (Vector(0.0, 0.0, 0.0), Vector(0.5, 0.6, -0.2)),
    (Vector(0.5, 0.6, -0.2), Vector(0.9, 0.85, 0.0)),
    (Vector(0.5, 0.6, -0.2), Vector(0.4, 1.05, -0.3)),
    (Vector(0.0, 0.0, 0.0), Vector(-0.7, -0.2, -0.3)),
    (Vector(0.0, 0.0, 0.0), Vector(0.15, -0.6, 0.2)),
    (Vector(0.15, -0.6, 0.2), Vector(0.55, -1.05, 0.1)),
];

/// A soma, dendrites that taper away from it, an axon down and out.
pub(super) fn neuron(point: Vector) -> f32 {
    let dendrites = NEURON.iter().fold(point.len() - 0.24, |nearest, (start, end)| {
        nearest.min(seg(point, *start, *end) - 0.09 + 0.03 * start.len())
    });

    dendrites.min(seg(point, Vector(0.0, 0.0, 0.0), Vector(-0.2, -1.1, -0.1)) - 0.07)
}

fn mycelium_net() -> &'static [(Vector, Vector, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();

    NET.get_or_init(|| {
        let mut out = Vec::new();

        for (i, direction) in sphere_dirs(5).into_iter().enumerate() {
            let branch = Branch {
                start: Vector(0.0, 0.0, 0.0),
                direction,
                length: 0.42,
                radius: 0.075,
                depth: 2,
                spread: 0.6,
                seed: 11 + i as u64,
            };

            grow(&mut out, &branch);
        }

        out
    })
}

/// A net of hyphae from a knot; it breathes.
pub(super) fn mycelium(point: Vector, time: f32) -> f32 {
    let pulse = 1.0 + 0.04 * (time * 1.5).sin();

    (tubes(point * (1.0 / pulse), mycelium_net()) * pulse).min(point.len() - 0.2)
}

/// A biconcave disc: a fat ring, the middle a thin membrane.
pub(super) fn blood_cell(point: Vector) -> f32 {
    smin(torus(point, 0.55, 0.28), cylinder(point, 0.6, 0.1), 0.12)
}

/// A Y of 3 thick arms.
pub(super) fn antibody(point: Vector) -> f32 {
    let stem = seg(point, Vector(0.0, -0.95, 0.0), Vector(0.0, -0.05, 0.0));
    let left = seg(point, Vector(-0.08, 0.0, 0.0), Vector(-0.72, 0.85, 0.0));
    let right = seg(point, Vector(0.08, 0.0, 0.0), Vector(0.72, 0.85, 0.0));

    stem.min(left).min(right) - 0.17
}

/// A rod, 3 flagella that whip behind it.
pub(super) fn bacillus(point: Vector, time: f32) -> f32 {
    let body = seg(point, Vector(-0.55, 0.15, 0.0), Vector(0.55, 0.15, 0.0)) - 0.3;

    let tails = (0..3).fold(f32::MAX, |nearest, tail| {
        let offset = tail as f32;

        let points: Vec<Vector> = (0..10)
            .map(|i| {
                let along = i as f32 / 9.0;
                let whip = 0.15 * (along * 9.0 - time * 6.0 + offset * 2.0).sin();

                Vector(0.7 + i as f32 * 0.06, 0.15 - along * 0.9 + 0.1 * offset, whip)
            })
            .collect();

        nearest.min(path(point, &points) - 0.05)
    });

    body.min(tails)
}

/// A corkscrew rod that turns.
pub(super) fn spirillum(point: Vector, time: f32) -> f32 {
    let angle = point.0 * 4.0 + time * 2.0;
    let center = Vector(point.0, 0.38 * angle.cos(), 0.38 * angle.sin());

    ((point - center).len() * 0.55 - 0.13).max(point.0.abs() - 1.0)
}

/// A blob that reaches out with 4 pseudopods.
pub(super) fn amoeba(point: Vector, time: f32) -> f32 {
    let local = point * (1.0 / 1.35);
    let body = ellipsoid(local, Vector(0.55, 0.42, 0.5));

    let reaching = (0..4).fold(body, |nearest, arm| {
        let offset = arm as f32;
        let angle = offset * TAU / 4.0 + 0.3 * (time * 0.7 + offset).sin();
        let reach = 0.65 + 0.25 * (time * 0.9 + offset * 1.7).sin();
        let tip = Vector(angle.cos() * reach, 0.15 * offset.sin(), angle.sin() * reach);

        smin(nearest, seg(local, Vector(0.0, 0.0, 0.0), tip) - 0.16, 0.18)
    });

    reaching * 1.35
}

/// A berry of 12 cells, each breathing on its own.
pub(super) fn morula(point: Vector, time: f32) -> f32 {
    sphere_dirs(12)
        .into_iter()
        .enumerate()
        .fold(f32::MAX, |nearest, (i, dir)| {
            let wobble = 0.03 * (time * 1.5 + i as f32).sin();

            smin(nearest, (point - dir * (0.55 + wobble)).len() - 0.36, 0.06)
        })
}

/// An X of 4 thick arms, a pinch at the middle; it sways.
pub(super) fn chromosome(point: Vector, time: f32) -> f32 {
    let local = point.rot_z(0.15 * (time * 0.8).sin());
    let middle = Vector(0.0, 0.0, 0.0);
    let arms = [
        Vector(-0.55, 0.95, 0.0),
        Vector(0.55, 0.95, 0.0),
        Vector(-0.5, -0.95, 0.0),
        Vector(0.5, -0.95, 0.0),
    ]
    .iter()
    .fold(f32::MAX, |nearest, tip| nearest.min(seg(local, *tip, middle) - 0.19));

    arms.max(-(local.len() - 0.1)).min(local.len() - 0.18)
}

/// An icosahedral capsid, a fiber with a knob at each of its 12 vertices.
pub(super) fn adenovirus(point: Vector) -> f32 {
    icosa_dirs().iter().fold(icosa(point, 0.55), |nearest, dir| {
        let fiber = seg(point, *dir * 0.6, *dir * 1.0) - 0.035;

        nearest.min(fiber).min((point - *dir * 1.05).len() - 0.1)
    })
}

/// The near half cut away: the cristae, folds across the inside, show.
pub(super) fn mitochondrion(point: Vector) -> f32 {
    let outer = ellipsoid(point, Vector(1.0, 0.48, 0.5));
    let shell = (outer.abs() - 0.05).max(point.2);
    let folds = (outer + 0.08)
        .max((point.0 * 4.0).sin().abs() * 0.25 - 0.06)
        .max(point.2);

    shell.min(folds)
}

/// Tilted toward the camera, 0 turn: its middle boils, as busy as the agent.
pub(super) fn diatom(point: Vector, time: f32) -> f32 {
    let local = point.rot_x(0.75).rot_z(0.2);
    let radius = len2(local.0, local.2);
    let rib = 0.025 * (local.2.atan2(local.0) * 12.0).cos().max(0.0);
    let boil = (local.0 * 9.0 + time * 7.0).sin() * (local.2 * 8.0 - time * 5.0).sin()
        + (local.0 * 5.0 - local.2 * 6.0 + time * 9.0).sin() * 0.6;
    let middle = (0.48 - radius).max(0.0) / 0.48;
    let pill = cylinder(
        local,
        0.95,
        0.18 + rib + 0.14 * boil * super::super::activity() * middle,
    );

    (pill * 0.7).min(torus(local, 0.95, 0.12)).max(radius - 1.1)
}

/// A grape bunch of round cells.
pub(super) fn cocci(point: Vector, time: f32) -> f32 {
    let bunch = sphere_dirs(9)
        .into_iter()
        .enumerate()
        .fold(f32::MAX, |nearest, (i, dir)| {
            let radius = 0.3 + 0.05 * hash(i as u64);
            let bob = Vector(0.0, 0.03 * (time * 1.2 + i as f32).sin(), 0.0);
            let center = dir * (0.5 + 0.1 * hash(i as u64 + 7)) + bob;

            nearest.min((point - center).len() - radius)
        });

    bunch.min(point.len() - 0.32)
}

/// A ball packed with short cones, pits between them.
pub(super) fn pollen(point: Vector) -> f32 {
    sphere_dirs(30).into_iter().fold(point.len() - 0.68, |nearest, dir| {
        let along = point.dot(dir);
        let off = (point - dir * along).len();
        let spike = (off - 0.16 * (1.0 - (along - 0.6) / 0.38))
            .max(0.6 - along)
            .max(along - 0.98);

        nearest.min(spike * 0.7)
    })
}

/// A hollow ball of cells, its near side open: daughter colonies turn inside.
pub(super) fn volvox(point: Vector, time: f32) -> f32 {
    let shell = (point.len() - 0.9).abs() - 0.07;
    let bumps = sphere_dirs(40)
        .into_iter()
        .map(|dir| (point - dir * 0.9).len() - 0.09)
        .fold(f32::MAX, f32::min);

    let daughters = (0..3).fold(f32::MAX, |nearest, daughter| {
        let angle = daughter as f32 * TAU / 3.0 + time * 0.3;
        let center = Vector(0.4 * angle.cos(), 0.15 * (daughter as f32 - 1.0), 0.4 * angle.sin());

        nearest.min((point - center).len() - 0.22)
    });

    shell.min(bumps).max(-(point.2 - 0.35)).min(daughters)
}
