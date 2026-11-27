//! SDF building blocks of the math, bio, space and gem bases.

use super::sdf::Vector;
use std::f32::consts::{PI, TAU};

pub(crate) fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Distance to the segment START-END.
pub(crate) fn seg(point: Vector, start: Vector, end: Vector) -> f32 {
    let from_start = point - start;
    let along = end - start;
    let share = (from_start.dot(along) / along.dot(along).max(1e-6)).clamp(0.0, 1.0);

    (from_start - along * share).len()
}

/// A ring in the xz plane.
pub(crate) fn torus(point: Vector, big: f32, small: f32) -> f32 {
    len2(len2(point.0, point.2) - big, point.1) - small
}

pub(crate) fn rbox(point: Vector, half: Vector) -> f32 {
    let offset = Vector(point.0.abs() - half.0, point.1.abs() - half.1, point.2.abs() - half.2);
    let outside = len2(len2(offset.0.max(0.0), offset.1.max(0.0)), offset.2.max(0.0));

    outside + offset.0.max(offset.1).max(offset.2).min(0.0)
}

/// Smooth union of 2 distances, blend width WIDTH.
pub(crate) fn smin(first: f32, second: f32, width: f32) -> f32 {
    let share = (0.5 + 0.5 * (second - first) / width).clamp(0.0, 1.0);

    second + (first - second) * share - width * share * (1.0 - share)
}

/// An ellipsoid of radii RADII (approximate distance, fine for marching).
pub(crate) fn ellipsoid(point: Vector, radii: Vector) -> f32 {
    let scaled = Vector(point.0 / radii.0, point.1 / radii.1, point.2 / radii.2).len();
    let squared = Vector(
        point.0 / (radii.0 * radii.0),
        point.1 / (radii.1 * radii.1),
        point.2 / (radii.2 * radii.2),
    )
    .len();

    scaled * (scaled - 1.0) / squared.max(1e-6)
}

/// A capped cylinder along y: RADIUS, half height HALF.
pub(crate) fn cylinder(point: Vector, radius: f32, half: f32) -> f32 {
    let (across, up) = (len2(point.0, point.2) - radius, point.1.abs() - half);

    len2(across.max(0.0), up.max(0.0)) + across.max(up).min(0.0)
}

/// A cone along y: RADIUS at the base (y 0), the tip at y HEIGHT.
pub(crate) fn cone(point: Vector, radius: f32, height: f32) -> f32 {
    let across = len2(point.0, point.2);

    ((across * height + point.1 * radius - radius * height) / len2(height, radius)).max(-point.1)
}

/// Max over |p·n| - RADIUS: a convex solid with those face normals.
pub(crate) fn planes(point: Vector, normals: &[Vector], radius: f32) -> f32 {
    normals
        .iter()
        .map(|face| point.dot(*face).abs())
        .fold(f32::MIN, f32::max)
        - radius
}

/// COUNT directions spread evenly over the sphere (a Fibonacci lattice).
pub(crate) fn sphere_dirs(count: usize) -> Vec<Vector> {
    let golden = PI * (3.0 - 5f32.sqrt());

    (0..count)
        .map(|i| {
            let height = 1.0 - 2.0 * (i as f32 + 0.5) / count as f32;
            let radius = (1.0 - height * height).sqrt();
            let angle = golden * i as f32;

            Vector(radius * angle.cos(), height, radius * angle.sin())
        })
        .collect()
}

/// A ring of COUNT facet normals around y, each tilted TILT up from the horizontal.
pub(crate) fn ring(count: usize, tilt: f32, turn: f32) -> Vec<Vector> {
    (0..count)
        .map(|i| {
            let angle = TAU * i as f32 / count as f32 + turn;

            Vector(tilt.cos() * angle.cos(), tilt.sin(), tilt.cos() * angle.sin())
        })
        .collect()
}

/// Distance to the polyline POINTS.
pub(crate) fn path(point: Vector, points: &[Vector]) -> f32 {
    points
        .windows(2)
        .map(|pair| seg(point, pair[0], pair[1]))
        .fold(f32::MAX, f32::min)
}

/// Distance to the closed polyline POINTS (back to the start).
pub(crate) fn closed_path(point: Vector, points: &[Vector]) -> f32 {
    (0..points.len())
        .map(|i| seg(point, points[i], points[(i + 1) % points.len()]))
        .fold(f32::MAX, f32::min)
}

/// Tubes along segments: (start, end, radius).
pub(crate) fn tubes(point: Vector, list: &[(Vector, Vector, f32)]) -> f32 {
    list.iter()
        .map(|(start, end, radius)| seg(point, *start, *end) - radius)
        .fold(f32::MAX, f32::min)
}

/// The 12 vertex directions of an icosahedron.
pub(crate) fn icosa_dirs() -> [Vector; 12] {
    let phi = std::f32::consts::GOLDEN_RATIO;
    let raw = [
        (0.0, 1.0, phi),
        (0.0, -1.0, phi),
        (0.0, 1.0, -phi),
        (0.0, -1.0, -phi),
        (1.0, phi, 0.0),
        (-1.0, phi, 0.0),
        (1.0, -phi, 0.0),
        (-1.0, -phi, 0.0),
        (phi, 0.0, 1.0),
        (-phi, 0.0, 1.0),
        (phi, 0.0, -1.0),
        (-phi, 0.0, -1.0),
    ];

    raw.map(|(x, y, depth)| Vector(x, y, depth).norm())
}

/// An icosahedron of inradius RADIUS.
pub(crate) fn icosa(point: Vector, radius: f32) -> f32 {
    let phi = std::f32::consts::GOLDEN_RATIO;
    let inverse = 1.0 / phi;
    let normals = [
        Vector(1.0, 1.0, 1.0),
        Vector(-1.0, 1.0, 1.0),
        Vector(1.0, -1.0, 1.0),
        Vector(1.0, 1.0, -1.0),
        Vector(0.0, inverse, phi),
        Vector(0.0, inverse, -phi),
        Vector(inverse, phi, 0.0),
        Vector(-inverse, phi, 0.0),
        Vector(phi, 0.0, inverse),
        Vector(-phi, 0.0, inverse),
    ];

    normals
        .iter()
        .map(|face| point.dot(face.norm()).abs())
        .fold(f32::MIN, f32::max)
        - radius
}

/// The fold of POINT into 1 of SIDES sectors around y: (along the sector's middle, across).
pub(crate) fn sector(point: Vector, sides: f32) -> (f32, f32) {
    let width = TAU / sides;
    let angle = point.2.atan2(point.0).rem_euclid(width) - width / 2.0;
    let radius = len2(point.0, point.2);

    (radius * angle.cos(), radius * angle.sin())
}
