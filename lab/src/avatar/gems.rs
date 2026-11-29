//! Lab only: gem and crystal bases for geo. Cuts (brilliant, emerald, princess, trillion,
//! marquise, baguette, rose), crystal habits (point, geode, bismuth hopper, pyrite cubes,
//! snowflake, twinned cubes, garnet, tourmaline) and 2 archimedean solids. Out after a look at
//! 7x4: the geode (its open side does not show).

use super::kit::{len2, planes, rbox, ring, seg, sphere_dirs};
use super::sdf::V;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gem {
    Brilliant,
    EmeraldCut,
    Princess,
    Trillion,
    Marquise,
    Baguette,
    RoseCut,
    CrystalPoint,
    Geode,
    Bismuth,
    Pyrite,
    Snowflake,
    TwinCubes,
    Garnet,
    Tourmaline,
    Cuboctahedron,
    TruncatedOcta,
}

/// Inside every half space n·p ≤ r: a convex solid, one-sided planes.
fn hull(p: V, faces: &[(V, f32)]) -> f32 {
    faces.iter().map(|(n, r)| p.dot(*n) - r).fold(f32::MIN, f32::max)
}

/// A brilliant-like cut: N crown facets at CROWN tilt, N pavilion facets at PAVILION tilt, a
/// table at TABLE, a girdle of radius 1 (scaled by K).
fn cut(p: V, sides: usize, crown: f32, pavilion: f32, table: f32, k: f32) -> f32 {
    let q = p * (1.0 / k);
    let mut faces: Vec<(V, f32)> = ring(sides, crown, 0.0).into_iter().map(|n| (n, 0.92 * crown.cos() + 0.1 * crown.sin())).collect();
    faces.extend(ring(sides, -pavilion, PI / sides as f32).into_iter().map(|n| (n, 0.92 * pavilion.cos() + 0.0)));
    faces.push((V(0.0, 1.0, 0.0), table));
    hull(q, &faces).max(len2(q.0, q.2) - 1.0) * k
}

/// A faceted gem from its FOOTPRINT distance (≤ 0 inside) at height Y: bevels up to a table at
/// TABLE, a girdle at y = 0, a pavilion down to a point.
fn step_profile(footprint: f32, y: f32, table: f32) -> f32 {
    footprint.max(y - table).max(footprint + y - 0.1).max(footprint * 1.2 - y) * 0.6
}

impl Gem {
    pub fn name(self) -> String {
        match self {
            Gem::Brilliant => "brilliant cut",
            Gem::EmeraldCut => "emerald cut",
            Gem::Princess => "princess cut",
            Gem::Trillion => "trillion cut",
            Gem::Marquise => "marquise cut",
            Gem::Baguette => "baguette cut",
            Gem::RoseCut => "rose cut",
            Gem::CrystalPoint => "crystal point",
            Gem::Geode => "amethyst geode",
            Gem::Bismuth => "bismuth hopper",
            Gem::Pyrite => "pyrite cubes",
            Gem::Snowflake => "snowflake",
            Gem::TwinCubes => "twinned cubes",
            Gem::Garnet => "garnet",
            Gem::Tourmaline => "tourmaline",
            Gem::Cuboctahedron => "cuboctahedron",
            Gem::TruncatedOcta => "truncated octahedron",
        }
        .to_string()
    }

    pub fn dist(self, p: V, _t: f32) -> f32 {
        match self {
            Gem::Brilliant => cut(p - V(0.0, 0.15, 0.0), 8, 0.6, 0.72, 0.32, 0.95),
            Gem::EmeraldCut => {
                // a long octagon: bevels to a table on top, a pavilion below
                let footprint = (p.0.abs() - 0.95).max(p.2.abs() - 0.62).max((p.0.abs() + p.2.abs()) * 0.7 - 0.95);
                step_profile(footprint, p.1, 0.3)
            }
            Gem::Princess => {
                // a square table on an inverted pyramid
                let q = p - V(0.0, 0.25, 0.0);
                let top = q.1 - 0.2;
                let sides = q.0.abs().max(q.2.abs()) - 0.78;
                let pavilion = (q.0.abs().max(q.2.abs()) * 1.1 - q.1 - 0.85) / 1.5;
                top.max(sides).max(pavilion)
            }
            Gem::Trillion => {
                let a = p.2.atan2(p.0).rem_euclid(TAU / 3.0) - TAU / 6.0;
                let footprint = len2(p.0, p.2) * a.cos() - 0.62;
                step_profile(footprint, p.1, 0.25)
            }
            Gem::Marquise => {
                // 2 circle arcs meet in points
                let footprint = len2(p.0, p.2.abs() + 0.65) - 1.15;
                step_profile(footprint, p.1, 0.25)
            }
            Gem::Baguette => {
                let body = rbox(p, V(0.95, 0.22, 0.42));
                body.max(p.1 + p.2.abs() * 0.7 - 0.45).max(-p.1 + p.2.abs() * 0.9 - 0.45)
            }
            Gem::RoseCut => {
                // a faceted dome on a flat base
                let faces: Vec<(V, f32)> = ring(6, 0.35, 0.0).into_iter().chain(ring(6, 0.95, PI / 6.0)).map(|n| (n, 0.75)).chain([(V(0.0, -1.0, 0.0), 0.2)]).collect();
                hull(p - V(0.0, -0.2, 0.0), &faces)
            }
            Gem::CrystalPoint => {
                let sector = TAU / 6.0;
                let a = p.2.atan2(p.0).rem_euclid(sector) - sector / 2.0;
                let side = len2(p.0, p.2) * a.cos() - 0.38;
                side.max(side + (p.1 - 0.35) * 0.55).max(-p.1 - 1.0)
            }
            Gem::Geode => {
                // a half shell, open toward +z, crystal points grow in from its back wall
                let shell = ((p.len() - 0.9).abs() - 0.1).max(p.2);
                let mut teeth = f32::MAX;
                for dir in sphere_dirs(14).into_iter().filter(|dir| dir.2 < 0.1) {
                    teeth = teeth.min(seg(p, dir * 0.8, dir * 0.42) - 0.1);
                }
                shell.min(teeth)
            }
            Gem::Bismuth => {
                // stepped square frames, each smaller and higher: the hopper staircase
                let mut d = f32::MAX;
                for k in 0..4 {
                    let s = 0.9 - 0.2 * k as f32;
                    let y = -0.5 + 0.28 * k as f32;
                    let q = V(p.0, p.1 - y, p.2).rot_y(0.12 * k as f32);
                    let frame = rbox(q, V(s, 0.12, s)).max(-rbox(q, V(s - 0.18, 0.5, s - 0.18)));
                    d = d.min(frame);
                }
                d
            }
            Gem::Pyrite => {
                let cube = |c: V, s: f32, turn: f32| rbox((p - c).rot_y(turn).rot_x(turn * 0.7), V(s, s, s));
                cube(V(-0.2, -0.2, 0.0), 0.5, 0.2).min(cube(V(0.55, 0.35, 0.1), 0.32, 0.9)).min(cube(V(-0.45, 0.55, -0.2), 0.26, 1.7))
            }
            Gem::Snowflake => {
                // 6 arms in the xy plane, 1 pair of side branches each, a hub
                let r = len2(p.0, p.1);
                let sector = TAU / 6.0;
                let a = p.1.atan2(p.0).rem_euclid(sector) - sector / 2.0;
                let (u, v) = (r * a.cos(), (r * a.sin()).abs());
                let arm = (v - 0.07).max(u - 1.05);
                let branch = seg(V(u, v, 0.0), V(0.5, 0.0, 0.0), V(0.78, 0.28, 0.0)) - 0.065;
                arm.min(branch).min(r - 0.22).max(p.2.abs() - 0.07)
            }
            Gem::TwinCubes => {
                let s = 0.55;
                rbox(p, V(s, s, s)).min(rbox(p.rot_y(PI / 4.0).rot_x(0.6155), V(s, s, s)))
            }
            Gem::Garnet => {
                // a rhombic dodecahedron: 12 faces along the face diagonals
                let n = |x: f32, y: f32, z: f32| V(x, y, z).norm();
                planes(p, &[n(1.0, 1.0, 0.0), n(1.0, -1.0, 0.0), n(1.0, 0.0, 1.0), n(1.0, 0.0, -1.0), n(0.0, 1.0, 1.0), n(0.0, 1.0, -1.0)], 0.75)
            }
            Gem::Tourmaline => {
                // a long rounded-triangle prism, striated, a flat termination
                let a = p.2.atan2(p.0).rem_euclid(TAU / 3.0) - TAU / 6.0;
                let r = len2(p.0, p.2);
                let side = r * a.cos() - 0.3 - 0.03 * (a * 18.0).cos();
                side.max(p.1.abs() - 1.0).max(p.1 + r * 0.9 - 1.05) * 0.8
            }
            Gem::Cuboctahedron => {
                let cube = p.0.abs().max(p.1.abs()).max(p.2.abs()) - 0.68;
                let octa = (p.0.abs() + p.1.abs() + p.2.abs() - 1.02) * 0.577;
                cube.max(octa)
            }
            Gem::TruncatedOcta => {
                let octa = (p.0.abs() + p.1.abs() + p.2.abs() - 1.1) * 0.577;
                let cube = p.0.abs().max(p.1.abs()).max(p.2.abs()) - 0.73;
                octa.max(cube)
            }
        }
    }
}

/// Every gem base and its motions (geo motion names).
pub fn bases() -> Vec<(Gem, &'static [&'static str])> {
    use Gem::*;
    vec![
        (Brilliant, &["spin", "wobble"]),
        (EmeraldCut, &["tumble", "spin"]),
        (Princess, &["spin", "snap"]),
        (Trillion, &["spin", "tumble"]),
        (Marquise, &["tumble", "spin"]),
        (Baguette, &["tumble", "roll"]),
        (RoseCut, &["spin", "wobble"]),
        (CrystalPoint, &["spin", "wobble"]),
        (Bismuth, &["spin", "tumble"]),
        (Pyrite, &["tumble", "spin"]),
        (Snowflake, &["roll", "wobble"]),
        (TwinCubes, &["tumble", "snap"]),
        (Garnet, &["tumble", "snap"]),
        (Tourmaline, &["tumble", "spin"]),
        (Cuboctahedron, &["tumble", "snap"]),
        (TruncatedOcta, &["tumble", "spin"]),
    ]
}
