//! Gem and crystal bases of the geo family: cuts (brilliant, emerald, princess, trillion,
//! marquise, baguette, rose), crystal habits (point, bismuth hopper, pyrite cubes, snowflake,
//! twinned cubes, garnet, tourmaline), 2 archimedean solids.

use super::kit::{len2, planes, rbox, ring, sector, seg};
use super::sdf::Vector;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Gem {
    Brilliant,
    EmeraldCut,
    Princess,
    Trillion,
    Marquise,
    Baguette,
    RoseCut,
    CrystalPoint,
    Bismuth,
    Pyrite,
    Snowflake,
    TwinCubes,
    Garnet,
    Tourmaline,
    Cuboctahedron,
    TruncatedOcta,
}

impl Gem {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Gem::Brilliant => "brilliant cut",
            Gem::EmeraldCut => "emerald cut",
            Gem::Princess => "princess cut",
            Gem::Trillion => "trillion cut",
            Gem::Marquise => "marquise cut",
            Gem::Baguette => "baguette cut",
            Gem::RoseCut => "rose cut",
            Gem::CrystalPoint => "crystal point",
            Gem::Bismuth => "bismuth hopper",
            Gem::Pyrite => "pyrite cubes",
            Gem::Snowflake => "snowflake",
            Gem::TwinCubes => "twinned cubes",
            Gem::Garnet => "garnet",
            Gem::Tourmaline => "tourmaline",
            Gem::Cuboctahedron => "cuboctahedron",
            Gem::TruncatedOcta => "truncated octahedron",
        }
    }

    /// Distance at POINT.
    pub(crate) fn dist(self, point: Vector) -> f32 {
        let folded = point.abs();

        match self {
            Gem::Brilliant => brilliant(point - Vector(0.0, 0.15, 0.0)),
            Gem::EmeraldCut => {
                // a long octagon: bevels to a table on top, a pavilion below
                let footprint = (folded.0 - 0.95)
                    .max(folded.2 - 0.62)
                    .max((folded.0 + folded.2) * 0.7 - 0.95);

                step_profile(footprint, point.1, 0.3)
            }
            Gem::Princess => princess(point - Vector(0.0, 0.25, 0.0)),
            Gem::Trillion => step_profile(sector(point, 3.0).0 - 0.62, point.1, 0.25),
            // 2 circle arcs that meet in points
            Gem::Marquise => step_profile(len2(point.0, folded.2 + 0.65) - 1.15, point.1, 0.25),
            Gem::Baguette => rbox(point, Vector(0.95, 0.22, 0.42))
                .max(point.1 + folded.2 * 0.7 - 0.45)
                .max(-point.1 + folded.2 * 0.9 - 0.45),
            Gem::RoseCut => rose_cut(point - Vector(0.0, -0.2, 0.0)),
            Gem::CrystalPoint => {
                let side = sector(point, 6.0).0 - 0.38;

                side.max(side + (point.1 - 0.35) * 0.55).max(-point.1 - 1.0)
            }
            Gem::Bismuth => bismuth(point),
            Gem::Pyrite => pyrite(point),
            Gem::Snowflake => snowflake(point),
            Gem::TwinCubes => {
                let half = Vector(0.55, 0.55, 0.55);

                rbox(point, half).min(rbox(point.rot_y(PI / 4.0).rot_x(0.615_5), half))
            }
            Gem::Garnet => garnet(point),
            Gem::Tourmaline => tourmaline(point),
            Gem::Cuboctahedron => {
                (folded.0.max(folded.1).max(folded.2) - 0.68).max((folded.0 + folded.1 + folded.2 - 1.02) * 0.577)
            }
            Gem::TruncatedOcta => {
                ((folded.0 + folded.1 + folded.2 - 1.1) * 0.577).max(folded.0.max(folded.1).max(folded.2) - 0.73)
            }
        }
    }
}

/// Inside every half space n·p ≤ r: a convex solid of one-sided planes.
fn hull(point: Vector, faces: &[(Vector, f32)]) -> f32 {
    faces
        .iter()
        .map(|(normal, reach)| point.dot(*normal) - reach)
        .fold(f32::MIN, f32::max)
}

/// A brilliant cut: 8 crown facets, 8 pavilion facets, a table, a round girdle.
fn brilliant(point: Vector) -> f32 {
    let (crown, pavilion, scale) = (0.6f32, 0.72f32, 0.95);
    let local = point * (1.0 / scale);
    let mut faces: Vec<(Vector, f32)> = ring(8, crown, 0.0)
        .into_iter()
        .map(|normal| (normal, 0.92 * crown.cos() + 0.1 * crown.sin()))
        .collect();

    faces.extend(
        ring(8, -pavilion, PI / 8.0)
            .into_iter()
            .map(|normal| (normal, 0.92 * pavilion.cos())),
    );
    faces.push((Vector(0.0, 1.0, 0.0), 0.32));

    hull(local, &faces).max(len2(local.0, local.2) - 1.0) * scale
}

/// A faceted gem from its FOOTPRINT distance (≤ 0 inside) at HEIGHT: bevels up to a table at
/// TABLE, a girdle at y 0, a pavilion down to a point.
fn step_profile(footprint: f32, height: f32, table: f32) -> f32 {
    footprint
        .max(height - table)
        .max(footprint + height - 0.1)
        .max(footprint * 1.2 - height)
        * 0.6
}

/// A square table on an inverted pyramid.
fn princess(local: Vector) -> f32 {
    let square = local.0.abs().max(local.2.abs());

    (local.1 - 0.2)
        .max(square - 0.78)
        .max((square * 1.1 - local.1 - 0.85) / 1.5)
}

/// A faceted dome on a flat base.
fn rose_cut(local: Vector) -> f32 {
    let faces: Vec<(Vector, f32)> = ring(6, 0.35, 0.0)
        .into_iter()
        .chain(ring(6, 0.95, PI / 6.0))
        .map(|normal| (normal, 0.75))
        .chain([(Vector(0.0, -1.0, 0.0), 0.2)])
        .collect();

    hull(local, &faces)
}

/// Stepped square frames, each smaller and higher: the hopper staircase.
fn bismuth(point: Vector) -> f32 {
    (0..4).fold(f32::MAX, |nearest, step| {
        let offset = step as f32;
        let size = 0.9 - 0.2 * offset;
        let local = Vector(point.0, point.1 + 0.5 - 0.28 * offset, point.2).rot_y(0.12 * offset);
        let frame = rbox(local, Vector(size, 0.12, size)).max(-rbox(local, Vector(size - 0.18, 0.5, size - 0.18)));

        nearest.min(frame)
    })
}

/// 3 cubes grown into each other at odd angles.
fn pyrite(point: Vector) -> f32 {
    let cube = |center: Vector, size: f32, turn: f32| {
        rbox((point - center).rot_y(turn).rot_x(turn * 0.7), Vector(size, size, size))
    };

    cube(Vector(-0.2, -0.2, 0.0), 0.5, 0.2)
        .min(cube(Vector(0.55, 0.35, 0.1), 0.32, 0.9))
        .min(cube(Vector(-0.45, 0.55, -0.2), 0.26, 1.7))
}

/// 6 arms in the xy plane, 1 pair of side branches each, a hub.
fn snowflake(point: Vector) -> f32 {
    let radius = len2(point.0, point.1);
    let width = TAU / 6.0;
    let angle = point.1.atan2(point.0).rem_euclid(width) - width / 2.0;
    let (along, across) = (radius * angle.cos(), (radius * angle.sin()).abs());
    let arm = (across - 0.07).max(along - 1.05);
    let branch = seg(
        Vector(along, across, 0.0),
        Vector(0.5, 0.0, 0.0),
        Vector(0.78, 0.28, 0.0),
    ) - 0.065;

    arm.min(branch).min(radius - 0.22).max(point.2.abs() - 0.07)
}

/// A rhombic dodecahedron: 12 faces along the face diagonals.
fn garnet(point: Vector) -> f32 {
    let normals = [
        Vector(1.0, 1.0, 0.0).norm(),
        Vector(1.0, -1.0, 0.0).norm(),
        Vector(1.0, 0.0, 1.0).norm(),
        Vector(1.0, 0.0, -1.0).norm(),
        Vector(0.0, 1.0, 1.0).norm(),
        Vector(0.0, 1.0, -1.0).norm(),
    ];

    planes(point, &normals, 0.75)
}

/// A long rounded-triangle prism, striated, a flat termination.
fn tourmaline(point: Vector) -> f32 {
    let width = TAU / 3.0;
    let angle = point.2.atan2(point.0).rem_euclid(width) - width / 2.0;
    let radius = len2(point.0, point.2);
    let side = radius * angle.cos() - 0.3 - 0.03 * (angle * 18.0).cos();

    side.max(point.1.abs() - 1.0).max(point.1 + radius * 0.9 - 1.05) * 0.8
}
