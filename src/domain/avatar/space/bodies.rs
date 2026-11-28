//! Space bases: stars, black holes, planets, moons, small bodies.

use super::super::kit::{ellipsoid, len2, seg, sphere_dirs, torus};
use super::super::regi::hash;
use super::super::sdf::Vector;
use super::Space;
use std::f32::consts::{FRAC_PI_6, PI, TAU};

pub(super) fn dist(space: Space, point: Vector, time: f32) -> f32 {
    match space {
        Space::BlackHole => black_hole(point, time),
        Space::Pulsar => pulsar(point),
        Space::Wormhole => wormhole(point),
        Space::Atom => atom(point, time),
        Space::Supernova => supernova(point, time),
        Space::Sun => sun(point, time),
        Space::MilkyWay => milky_way(point, time),
        Space::Asteroid => asteroid(point),
        Space::Moon => moon(point),
        Space::BinaryStar => binary_star(point, time),
        Space::Quasar => quasar(point, time),
        Space::DysonRings => dyson_rings(point, time),
        Space::Orrery => orrery(point, time),
        Space::GasGiant => gas_giant(point),
        Space::Magnetar => magnetar(point, time),
        Space::Sparkle => sparkle(point, time),
        Space::Eclipse => eclipse(point, time),
        Space::PlanetMoon => planet_moon(point, time),
        Space::NewMoon => new_moon(point, time),
        _ => new_moon_shine(point),
    }
}

/// Tilted toward the camera: the void in the disk shows; clumps in spirals turn; the photon ring
/// stands across it.
fn black_hole(point: Vector, time: f32) -> f32 {
    let local = point.rot_x(0.85);
    let radius = len2(local.0, local.2);
    let angle = local.2.atan2(local.0);
    let clump = (2.0 * angle - 3.0 * radius.max(0.01).ln() + time * 1.6).cos().max(0.0);
    let disk = (local.1.abs() - 0.07 - 0.06 * clump)
        .max(0.5 - radius)
        .max(radius - 1.12)
        * 0.7;

    disk.min(torus(Vector(local.0, local.2, local.1), 0.5, 0.09))
}

/// A star, 2 beams along its tilted axis.
fn pulsar(point: Vector) -> f32 {
    let local = point.rot_z(0.45);
    let height = local.1.abs();
    let width = 0.04 + 0.28 * (height - 0.3).max(0.0);
    let beam = (len2(local.0, local.2) - width).max(height - 1.15).max(0.3 - height) * 0.8;

    (local.len() - 0.36).min(beam)
}

/// A throat that widens to 2 mouths, a ring on each.
fn wormhole(point: Vector) -> f32 {
    let throat = len2(point.0, point.2) - (0.16 + 0.9 * point.1 * point.1).sqrt();
    let shell = (throat.abs() - 0.06).max(point.1.abs() - 0.85) * 0.6;
    let mouths = torus(Vector(point.0, point.1.abs() - 0.85, point.2), 0.9, 0.07);

    shell.min(mouths)
}

/// A nucleus, 3 orbits, an electron on each.
fn atom(point: Vector, time: f32) -> f32 {
    [0.0f32, 1.05, 2.1]
        .iter()
        .enumerate()
        .fold(point.len() - 0.24, |nearest, (i, tilt)| {
            let local = point.rot_y(*tilt).rot_x(1.15);
            let angle = time * 2.4 + i as f32 * 2.1;
            let electron = Vector(0.92 * angle.cos(), 0.0, 0.92 * angle.sin());

            nearest
                .min(torus(local, 0.92, 0.045))
                .min((local - electron).len() - 0.11)
        })
}

/// 2 shells of debris blow out in turn; each grows from nothing and fades to nothing: 0 seam.
fn supernova(point: Vector, time: f32) -> f32 {
    (0..2u64).fold(point.len() - 0.2, |nearest, shell| {
        let age = (time * 0.3 + shell as f32 * 0.5).fract();
        let fade = (age * PI).sin();
        let radius = 0.3 + 0.75 * age;

        let debris = sphere_dirs(14)
            .into_iter()
            .enumerate()
            .fold(f32::MAX, |closest, (i, dir)| {
                let reach = radius * (0.85 + 0.3 * hash(i as u64 + shell * 31));

                closest.min((point - dir * reach).len() - 0.17 * fade)
            });

        nearest
            .min(debris)
            .min(torus(point.rot_x(0.5 + shell as f32), radius * 0.95, 0.05 * fade))
    })
}

/// A sun, 3 prominences: arcs that rise off the surface and fall back.
fn sun(point: Vector, time: f32) -> f32 {
    let surface = point.len() - 0.66;

    (0..3).fold(surface, |nearest, flare| {
        let offset = flare as f32;
        let angle = offset * TAU / 3.0 + 0.4;
        let lift = 0.2 + 0.12 * (time * 1.1 + offset * 2.0).sin();
        let foot = Vector(angle.cos(), 0.25 * (offset - 1.0), angle.sin()) * 0.66;
        let local = (point - foot).rot_y(-angle);

        nearest.min(torus(Vector(local.0, local.2, local.1), lift + 0.05, 0.06).max(-surface))
    })
}

/// 2 tall arms over a thin disk: a swirl, face on; a small bulge.
fn milky_way(point: Vector, time: f32) -> f32 {
    let radius = len2(point.0, point.2);
    let angle = point.2.atan2(point.0);
    let arm = (2.0 * angle - 2.2 * radius.max(0.05).ln() - time * 0.5).cos().max(0.0);
    let height = 0.03 + 0.3 * arm * (1.0 - radius / 1.1).max(0.0);
    let inner = (0.45 - radius).max(0.0) * 4.0;
    let disk = (point.1.abs() - height).max(radius - 1.1).max(0.25 - arm.max(inner)) * 0.5;

    disk.min(ellipsoid(point, Vector(0.26, 0.2, 0.26)))
}

/// A lumpy rock, 2 craters.
fn asteroid(point: Vector) -> f32 {
    let lumps =
        0.11 * (point.0 * 3.1 + 1.0).sin() * (point.1 * 2.7).cos() + 0.07 * (point.2 * 4.3 + point.0 * 2.0).sin();
    let rock = (ellipsoid(point, Vector(0.95, 0.62, 0.7)) + lumps) * 0.7;

    rock.max(-((point - Vector(0.35, 0.45, 0.45)).len() - 0.25))
        .max(-((point - Vector(-0.5, 0.1, 0.5)).len() - 0.2))
}

/// A ball, 7 craters.
fn moon(point: Vector) -> f32 {
    sphere_dirs(7)
        .into_iter()
        .enumerate()
        .fold(point.len() - 0.88, |surface, (i, dir)| {
            let radius = 0.16 + 0.12 * hash(i as u64 + 3);

            surface.max(-((point - dir * (0.88 + radius * 0.55)).len() - radius))
        })
}

/// 2 stars that circle each other, a stream of matter, a disk around the small one.
fn binary_star(point: Vector, time: f32) -> f32 {
    let angle = time * 1.3;
    let big = Vector(0.45 * angle.cos(), 0.0, 0.45 * angle.sin());
    let small = Vector(-0.62 * angle.cos(), 0.0, -0.62 * angle.sin());
    let stream = seg(point, big, small) - 0.07;
    let disk = torus(point - small, 0.32, 0.05);

    ((point - big).len() - 0.42)
        .min((point - small).len() - 0.18)
        .min(stream)
        .min(disk)
}

/// A disk, a core, 2 jets that pulse outward.
fn quasar(point: Vector, time: f32) -> f32 {
    let radius = len2(point.0, point.2);
    let disk = (point.1.abs() - 0.07).max(0.22 - radius).max(radius - 0.95);
    let jets = (radius - 0.07 - 0.03 * (point.1 * 6.0 - time * 5.0).sin().abs()).max(point.1.abs() - 1.15);

    disk.min(jets).min(point.len() - 0.18)
}

/// A star, 4 tilted rings that turn, each at its own speed.
fn dyson_rings(point: Vector, time: f32) -> f32 {
    [0.0f32, 0.8, 1.6, 2.4]
        .iter()
        .enumerate()
        .fold(point.len() - 0.3, |nearest, (i, tilt)| {
            let spin = time * (0.6 + 0.2 * i as f32);
            let local = point.rot_y(*tilt).rot_x(1.2 + 0.2 * i as f32).rot_y(spin);

            nearest.min(torus(local, 0.85, 0.05))
        })
}

/// A sun, 3 orbits, a planet on each.
fn orrery(point: Vector, time: f32) -> f32 {
    [0.5f32, 0.78, 1.05]
        .iter()
        .enumerate()
        .fold(point.len() - 0.26, |nearest, (i, radius)| {
            let angle = time * (1.6 - 0.4 * i as f32) + i as f32 * 2.0;
            let planet = Vector(radius * angle.cos(), 0.0, radius * angle.sin());

            nearest
                .min(torus(point, *radius, 0.03))
                .min((point - planet).len() - (0.1 + 0.03 * i as f32))
        })
}

/// A banded ball, a storm.
fn gas_giant(point: Vector) -> f32 {
    let bands = 0.035 * (point.1 * 9.0).sin().abs();
    let storm = (point - Vector(0.45, -0.25, 0.6).norm() * 0.85).len() - 0.16;

    ((point.len() - 0.85 + bands) * 0.9).max(-storm)
}

/// A star, 4 field loops: circles in vertical planes through both poles; they turn.
fn magnetar(point: Vector, time: f32) -> f32 {
    (0..4).fold(point.len() - 0.28, |nearest, i| {
        let local = point.rot_y(i as f32 * TAU / 8.0 + time * 0.4);

        nearest.min(len2(len2(local.0.abs() - 0.5, local.1) - 0.52, local.2) - 0.045)
    })
}

/// A 4 point star in the xy plane; it twinkles.
fn sparkle(point: Vector, time: f32) -> f32 {
    let scale = 1.0 + 0.15 * (time * 3.0).sin();
    let (x, y) = (point.0.abs() / scale, point.1.abs() / scale);
    let thick = 0.1 * (1.0 - (x + y) / 1.1).max(0.2);
    let star = (x.sqrt() + y.sqrt() - 1.05_f32.sqrt()).max(point.2.abs() - thick);

    (star * 0.5).min(point.len() - 0.16)
}

/// The dark disk, the corona: rays in the plane facing the camera.
fn eclipse(point: Vector, time: f32) -> f32 {
    (0..12).fold(point.len() - 0.55, |nearest, i| {
        let angle = i as f32 * TAU / 12.0 + 0.1 * (time * 0.8).sin();
        let reach = 0.85 + 0.2 * ((i * 7) as f32).sin().abs();
        let (cos, sin) = (angle.cos(), angle.sin());

        nearest.min(
            seg(
                point,
                Vector(0.55 * cos, 0.55 * sin, 0.0),
                Vector(reach * cos, reach * sin, 0.0),
            ) - 0.06,
        )
    })
}

/// A planet, a moon on a tilted orbit.
fn planet_moon(point: Vector, time: f32) -> f32 {
    let angle = time * 1.1;
    let moon = (point - Vector(angle.cos(), 0.25 * angle.sin(), angle.sin())).len() - 0.18;

    (point.len() - 0.62).min(moon)
}

/// The sliver that is left: a disk less a disk beside it, facing the camera, turned 30° to the
/// left; it waxes a little.
fn new_moon(point: Vector, time: f32) -> f32 {
    let local = point.rot_z(-FRAC_PI_6);
    let wax = 0.25 + 0.04 * (time * 0.5).sin();
    let sliver = (len2(local.0, local.1) - 0.85).max(-(len2(local.0 - wax, local.1) - 0.82));

    sliver.max(local.2.abs() - 0.14)
}

/// The sliver, and the dark face lit faintly by the earth: its rim, thin.
fn new_moon_shine(point: Vector) -> f32 {
    let sliver = (len2(point.0, point.1) - 0.85)
        .max(-(len2(point.0 - 0.3, point.1) - 0.82))
        .max(point.2.abs() - 0.14);
    let rim = len2(len2(point.0, point.1) - 0.85, point.2) - 0.05;

    sliver.min(rim)
}
