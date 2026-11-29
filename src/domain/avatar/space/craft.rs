//! Space bases: craft, stations, aliens.

use super::super::kit::{cone, cylinder, ellipsoid, len2, rbox, seg, smin, torus};
use super::super::sdf::Vector;
use super::Space;
use std::f32::consts::{PI, TAU};

pub(super) fn dist(space: Space, point: Vector, time: f32) -> f32 {
    match space {
        Space::Satellite => satellite(point),
        Space::RadioDish => radio_dish(point),
        Space::Lander => lander(point),
        Space::Capsule => capsule(point),
        Space::DomeBase => dome_base(point),
        Space::Ufo => saucer(point, time),
        Space::UfoBeam => ufo_beam(point, time),
        Space::GreyHead => grey_head(point),
        _ => mothership(point, time),
    }
}

/// A body, 2 solar panels on struts, a dish on a mast.
fn satellite(point: Vector) -> f32 {
    let mirrored = Vector(point.0.abs(), point.1, point.2);
    let body = rbox(point, Vector(0.24, 0.3, 0.24));
    let panels = rbox(Vector(mirrored.0 - 0.72, point.1, point.2), Vector(0.42, 0.03, 0.22));
    let struts = seg(mirrored, Vector(0.24, 0.0, 0.0), Vector(0.3, 0.0, 0.0)) - 0.05;
    let dish = (Vector(point.0, point.1 - 0.75, point.2).len() - 0.3)
        .abs()
        .max(0.55 - point.1)
        .max(point.1 - 0.72)
        - 0.02;
    let mast = seg(point, Vector(0.0, 0.3, 0.0), Vector(0.0, 0.55, 0.0)) - 0.04;

    body.min(panels).min(struts).min(dish.min(mast))
}

/// A tilted bowl, its feed, a mount, a base.
fn radio_dish(point: Vector) -> f32 {
    let local = (point - Vector(0.0, 0.25, 0.0)).rot_x(-0.6);
    let curve = 0.55 * (local.0 * local.0 + local.2 * local.2);
    let bowl = ((local.1 - curve).abs() * 0.7 - 0.05).max(len2(local.0, local.2) - 0.8);
    let feed = seg(local, Vector(0.0, 0.0, 0.0), Vector(0.0, 0.6, 0.0)) - 0.05;
    let mount = seg(point, Vector(0.0, 0.2, 0.0), Vector(0.0, -0.8, 0.0)) - 0.1;
    let base = cylinder(point - Vector(0.0, -0.9, 0.0), 0.45, 0.1);

    bowl.min(feed).min(mount).min(base)
}

/// A body, a cone on top, 4 legs with pads.
fn lander(point: Vector) -> f32 {
    let body = rbox(point - Vector(0.0, 0.05, 0.0), Vector(0.38, 0.25, 0.38));
    let top = cone(point - Vector(0.0, 0.3, 0.0), 0.32, 0.4);
    let folded = Vector(point.0.abs(), point.1, point.2.abs());
    let legs = seg(folded, Vector(0.3, -0.1, 0.3), Vector(0.72, -0.85, 0.72)) - 0.05;
    let pads = cylinder(folded - Vector(0.72, -0.88, 0.72), 0.13, 0.03);

    body.min(top).min(legs).min(pads)
}

/// A cone shell with a window, a heat shield under it.
fn capsule(point: Vector) -> f32 {
    let shell = cone(point - Vector(0.0, -0.5, 0.0), 0.75, 1.5).max(point.1 - 0.45);
    let shield = cylinder(point - Vector(0.0, -0.55, 0.0), 0.8, 0.06);
    let window = (point - Vector(0.0, 0.0, 0.5)).len() - 0.12;

    shell.max(-window).min(shield)
}

/// 2 domes on the ground, a tube between them, a mast with a dish.
fn dome_base(point: Vector) -> f32 {
    let ground = cylinder(point - Vector(0.0, -0.75, 0.0), 1.05, 0.05);
    let floor = -0.7 - point.1;
    let big = ((point - Vector(-0.25, -0.7, 0.0)).len() - 0.55).max(floor);
    let small = ((point - Vector(0.55, -0.7, 0.2)).len() - 0.32).max(floor);
    let tube = seg(point, Vector(-0.25, -0.55, 0.0), Vector(0.55, -0.55, 0.2)) - 0.1;
    let mast = seg(point, Vector(-0.25, -0.15, 0.0), Vector(-0.25, 0.7, 0.0)) - 0.04;
    let dish = (Vector(point.0 + 0.25, point.1 - 0.85, point.2).len() - 0.22)
        .abs()
        .max(0.8 - point.1)
        - 0.03;

    ground.min(big).min(small).min(tube).min(mast).min(dish)
}

/// A saucer, tilted toward the camera (the dome and the top of the hull show): a lens hull, a
/// dome, lights under the rim that run around.
fn saucer(point: Vector, time: f32) -> f32 {
    let local = point.rot_x(0.45);
    let hull = ellipsoid(local, Vector(1.05, 0.17, 1.05));
    let dome = ellipsoid(local - Vector(0.0, 0.12, 0.0), Vector(0.45, 0.42, 0.45));

    let lights = (0..8)
        .map(|i| {
            let angle = i as f32 * TAU / 8.0 + time * 0.9;

            (local - Vector(0.75 * angle.cos(), -0.15, 0.75 * angle.sin())).len() - 0.12
        })
        .fold(f32::MAX, f32::min);

    hull.min(dome).min(lights)
}

/// A small saucer high up; while the agent works or thinks, a beam down to the ground with rings
/// that sink through it (idle, blocked, done: the ship alone).
fn ufo_beam(point: Vector, time: f32) -> f32 {
    let ship = saucer((point - Vector(0.0, 0.62, 0.0)) * (1.0 / 0.6), time) * 0.6;

    if super::super::activity() < 0.3 {
        return ship;
    }

    let depth = 0.5 - point.1;
    let radius = 0.18 + 0.42 * (depth / 1.6).clamp(0.0, 1.0);
    let beam = ((len2(point.0, point.2) - radius).abs() - 0.035)
        .max(-depth)
        .max(depth - 1.6);

    let rings = (0..2).fold(f32::MAX, |nearest, ring| {
        let age = (time * 0.45 + ring as f32 * 0.5).fract();
        let fade = (age * PI).sin();

        nearest.min(torus(
            point - Vector(0.0, 0.5 - age * 1.6, 0.0),
            0.18 + 0.42 * age,
            0.06 * fade,
        ))
    });

    ship.min(beam).min(rings)
}

/// A large cranium, a narrow chin, a neck; 2 almond eyes cut clean through (dark at 7x4).
fn grey_head(point: Vector) -> f32 {
    let cranium = ellipsoid(point - Vector(0.0, 0.2, 0.0), Vector(0.62, 0.72, 0.6));
    let chin = ellipsoid(point - Vector(0.0, -0.42, 0.12), Vector(0.26, 0.34, 0.3));
    let neck = seg(point, Vector(0.0, -0.5, -0.05), Vector(0.0, -1.05, -0.1)) - 0.13;

    let eye = |side: f32| {
        let local = (point - Vector(0.26 * side, 0.0, 0.0)).rot_z(-0.5 * side);

        len2(local.0 / 0.26, local.1 / 0.13) * 0.13 - 0.13
    };

    smin(cranium, chin, 0.25).max(-eye(1.0)).max(-eye(-1.0)).min(neck)
}

/// A wide hull with rings of panels, a tower on top, a spire below, lights that run around.
fn mothership(point: Vector, time: f32) -> f32 {
    let angle = point.2.atan2(point.0);
    let radius = len2(point.0, point.2);
    let hull = ellipsoid(point, Vector(1.12, 0.2, 1.12));
    let panels = 0.025 * (radius * 14.0).sin().abs() + 0.02 * (angle * 16.0).sin().abs();
    let spire = cone(Vector(point.0, -(point.1 + 0.05), point.2), 0.3, 0.75);
    let tower = cylinder(point - Vector(0.0, 0.2, 0.0), 0.24, 0.12);

    let lights = (0..12)
        .map(|i| {
            let around = i as f32 * TAU / 12.0 + time * 0.5;

            (point - Vector(around.cos(), -0.06, around.sin())).len() - 0.08
        })
        .fold(f32::MAX, f32::min);

    ((hull + panels) * 0.8).min(spire).min(tower).min(lights)
}
