//! Lab only: new geo bases, shapes people find intriguing. Space (black hole, pulsar, wormhole,
//! atom), life (DNA, virus, phage, jellyfish, mitosis, neuron), math (Möbius strip, trefoil knot,
//! tesseract, Borromean rings), objects (hourglass, quartz, crescent).
//! Each fits a sphere of radius ~1.15; tubes stay ≥ 0.1 thick, so 1 dot of a 7x4 avatar still
//! catches them. Out after a look at 7x4 (lost in the box): nautilus, cinquefoil knot, Lorenz
//! attractor, Sierpinski tetrahedron (reads as a plain tetrahedron), radiolarian (reads as the
//! virus), spiral galaxy (a thin line), orb eye (a plain ball).

use super::sdf::V;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Novel {
    BlackHole,
    Pulsar,
    Wormhole,
    Atom,
    Dna,
    DnaTight,
    Virus,
    Phage,
    Jellyfish,
    Mitosis,
    Neuron,
    Mobius,
    Trefoil,
    Tesseract,
    Borromean,
    Hourglass,
    Quartz,
    Crescent,
}

fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn seg(p: V, a: V, b: V) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba)).clamp(0.0, 1.0);
    (pa - ba * h).len()
}

fn torus(p: V, big: f32, small: f32) -> f32 {
    len2(len2(p.0, p.2) - big, p.1) - small
}

fn rbox(p: V, b: V) -> f32 {
    let q = V(p.0.abs() - b.0, p.1.abs() - b.1, p.2.abs() - b.2);
    len2(len2(q.0.max(0.0), q.1.max(0.0)), q.2.max(0.0)) + q.0.max(q.1).max(q.2).min(0.0)
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// The trefoil, a (2, 3) torus knot, as 48 points of a closed path.
fn trefoil() -> &'static [V] {
    static PATH: std::sync::OnceLock<Vec<V>> = std::sync::OnceLock::new();
    PATH.get_or_init(|| {
        (0..48)
            .map(|i| {
                let s = TAU * i as f32 / 48.0;
                let r = 0.62 + 0.3 * (3.0 * s).cos();
                V(r * (2.0 * s).cos(), 0.3 * (3.0 * s).sin(), r * (2.0 * s).sin())
            })
            .collect()
    })
}

fn closed_path(p: V, points: &[V]) -> f32 {
    (0..points.len()).map(|i| seg(p, points[i], points[(i + 1) % points.len()])).fold(f32::MAX, f32::min)
}

/// The neuron: soma at the origin, branch segments (from, to).
const NEURON: [(V, V); 9] = [
    (V(0.0, 0.0, 0.0), V(-0.55, 0.55, 0.1)),
    (V(-0.55, 0.55, 0.1), V(-0.95, 0.6, 0.3)),
    (V(-0.55, 0.55, 0.1), V(-0.6, 1.0, -0.1)),
    (V(0.0, 0.0, 0.0), V(0.5, 0.6, -0.2)),
    (V(0.5, 0.6, -0.2), V(0.9, 0.85, 0.0)),
    (V(0.5, 0.6, -0.2), V(0.4, 1.05, -0.3)),
    (V(0.0, 0.0, 0.0), V(-0.7, -0.2, -0.3)),
    (V(0.0, 0.0, 0.0), V(0.15, -0.6, 0.2)),
    (V(0.15, -0.6, 0.2), V(0.55, -1.05, 0.1)),
];

fn icosa_dirs() -> [V; 12] {
    let phi = std::f32::consts::GOLDEN_RATIO;
    let raw = [(0.0, 1.0, phi), (0.0, -1.0, phi), (0.0, 1.0, -phi), (0.0, -1.0, -phi), (1.0, phi, 0.0), (-1.0, phi, 0.0), (1.0, -phi, 0.0), (-1.0, -phi, 0.0), (phi, 0.0, 1.0), (-phi, 0.0, 1.0), (phi, 0.0, -1.0), (-phi, 0.0, -1.0)];
    raw.map(|(x, y, z)| V(x, y, z).norm())
}

fn icosa(p: V, r: f32) -> f32 {
    let phi = std::f32::consts::GOLDEN_RATIO;
    let k = 1.0 / phi;
    let normals = [V(1.0, 1.0, 1.0), V(-1.0, 1.0, 1.0), V(1.0, -1.0, 1.0), V(1.0, 1.0, -1.0), V(0.0, k, phi), V(0.0, k, -phi), V(k, phi, 0.0), V(-k, phi, 0.0), V(phi, 0.0, k), V(-phi, 0.0, k)];
    normals.iter().map(|n| p.dot(n.norm()).abs()).fold(f32::MIN, f32::max) - r
}

impl Novel {
    pub fn name(self) -> String {
        match self {
            Novel::BlackHole => "black hole",
            Novel::Pulsar => "pulsar",
            Novel::Wormhole => "wormhole",
            Novel::Atom => "atom",
            Novel::Dna => "dna helix",
            Novel::DnaTight => "dna helix, tight",
            Novel::Virus => "virus",
            Novel::Phage => "bacteriophage",
            Novel::Jellyfish => "jellyfish",
            Novel::Mitosis => "mitosis",
            Novel::Neuron => "neuron",
            Novel::Mobius => "möbius strip",
            Novel::Trefoil => "trefoil knot",
            Novel::Tesseract => "tesseract",
            Novel::Borromean => "borromean rings",
            Novel::Hourglass => "hourglass",
            Novel::Quartz => "quartz cluster",
            Novel::Crescent => "crescent",
        }
        .to_string()
    }

    /// Distance at P, time T (the shapes that live: disks turn, cells split, bells pulse).
    pub fn dist(self, p: V, t: f32) -> f32 {
        match self {
            Novel::BlackHole => {
                // tilted toward the camera: the void in the disk shows; clumps in spirals turn;
                // the photon ring stands across it
                let q = p.rot_x(0.85);
                let r = len2(q.0, q.2);
                let a = q.2.atan2(q.0);
                let clump = (2.0 * a - 3.0 * r.max(0.01).ln() + t * 1.6).cos().max(0.0);
                let disk = (q.1.abs() - 0.07 - 0.06 * clump).max(0.5 - r).max(r - 1.12) * 0.7;
                disk.min(torus(V(q.0, q.2, q.1), 0.5, 0.09))
            }
            Novel::Pulsar => {
                let q = p.rot_z(0.45);
                let y = q.1.abs();
                let beam = (len2(q.0, q.2) - (0.04 + 0.28 * (y - 0.3).max(0.0))).max(y - 1.15).max(0.3 - y) * 0.8;
                (q.len() - 0.36).min(beam)
            }
            Novel::Wormhole => {
                let throat = len2(p.0, p.2) - (0.16 + 0.9 * p.1 * p.1).sqrt();
                let shell = (throat.abs() - 0.06).max(p.1.abs() - 0.85) * 0.6;
                let mouths = torus(V(p.0, p.1.abs() - 0.85, p.2), 0.9, 0.07);
                shell.min(mouths)
            }
            Novel::Atom => {
                let mut d = p.len() - 0.24;
                for (i, tilt) in [0.0f32, 1.05, 2.1].iter().enumerate() {
                    let q = p.rot_y(*tilt).rot_x(1.15);
                    d = d.min(torus(q, 0.92, 0.045));
                    let a = t * 2.4 + i as f32 * 2.1;
                    let electron = V(0.92 * a.cos(), 0.0, 0.92 * a.sin());
                    d = d.min((q - electron).len() - 0.11);
                }
                d
            }
            Novel::Dna | Novel::DnaTight => {
                // upright, it turns about its own axis: the strands travel up
                let k = if self == Novel::Dna { 3.2 } else { 4.6 };
                let angle = p.1 * k + t * 2.2;
                let (c, s) = (angle.cos() * 0.48, angle.sin() * 0.48);
                let strand = len2(p.0 - c, p.2 - s).min(len2(p.0 + c, p.2 + s)) * 0.62 - 0.11;
                // the rungs: 1 per step, a bar through the axis between the 2 strands
                let step = 0.3;
                let y = (p.1 / step).round() * step;
                let rung_angle = y * k + t * 2.2;
                let end = V(rung_angle.cos() * 0.48, y, rung_angle.sin() * 0.48);
                let rung = seg(p, end, V(-end.0, y, -end.2)) - 0.06;
                strand.min(rung).max(p.1.abs() - 1.05)
            }
            Novel::Virus => {
                let mut d = p.len() - 0.58;
                for dir in icosa_dirs() {
                    d = d.min(seg(p, dir * 0.5, dir * 0.88) - 0.06).min((p - dir * 0.92).len() - 0.12);
                }
                d
            }
            Novel::Phage => {
                let head = icosa(p - V(0.0, 0.55, 0.0), 0.36);
                let tail = (len2(p.0, p.2) - 0.1).max((p.1 + 0.2).abs() - 0.38);
                let collar = (len2(p.0, p.2) - 0.2).max((p.1 - 0.17).abs() - 0.05);
                let plate = (len2(p.0, p.2) - 0.24).max((p.1 + 0.6).abs() - 0.05);
                let mut legs = f32::MAX;
                for i in 0..6 {
                    let a = i as f32 * TAU / 6.0;
                    let (c, s) = (a.cos(), a.sin());
                    let knee = V(c * 0.62, -0.5, s * 0.62);
                    legs = legs.min(seg(p, V(c * 0.2, -0.6, s * 0.2), knee)).min(seg(p, knee, V(c * 0.85, -1.08, s * 0.85)));
                }
                head.min(tail).min(collar).min(plate).min(legs - 0.05)
            }
            Novel::Jellyfish => {
                let beat = 1.0 + 0.12 * (t * 2.2).sin();
                let q = V(p.0 * beat, (p.1 - 0.35) / beat, p.2 * beat);
                let bell = ((q.len() - 0.68).abs() - 0.08).max(-q.1 - 0.05) / beat;
                let mut arms = f32::MAX;
                for i in 0..6 {
                    let a = i as f32 * TAU / 6.0;
                    let sway = 0.12 * (p.1 * 4.0 + t * 2.0 + i as f32).sin();
                    arms = arms.min(len2(p.0 - 0.5 * a.cos() - sway, p.2 - 0.5 * a.sin()).max((p.1 + 0.4).abs() - 0.75) - 0.05);
                }
                let frills = len2(p.0 + 0.08 * (p.1 * 5.0 + t).sin(), p.2).max((p.1 + 0.15).abs() - 0.5) - 0.12;
                bell.min(arms).min(frills)
            }
            Novel::Mitosis => {
                let split = 0.08 + 0.42 * (0.5 + 0.5 * (t * 0.9).sin());
                let c = V(split, 0.0, 0.0);
                let r = 0.62 - 0.12 * (split - 0.08) / 0.42;
                smin((p - c).len() - r, (p + c).len() - r, 0.3)
            }
            Novel::Neuron => {
                let mut d = p.len() - 0.24;
                for (from, to) in NEURON {
                    // branches taper: thick at the soma
                    d = d.min(seg(p, from, to) - 0.09 + 0.03 * from.len());
                }
                // the axon, down and out
                d.min(seg(p, V(0.0, 0.0, 0.0), V(-0.2, -1.1, -0.1)) - 0.07)
            }
            Novel::Mobius => {
                let r = len2(p.0, p.2);
                let a = p.2.atan2(p.0);
                let (x, y) = (r - 0.66, p.1);
                let half = a / 2.0;
                let (u, v) = (x * half.cos() + y * half.sin(), -x * half.sin() + y * half.cos());
                (len2((u.abs() - 0.4).max(0.0), (v.abs() - 0.1).max(0.0)) + (u.abs() - 0.4).max(v.abs() - 0.1).min(0.0)) * 0.7
            }
            Novel::Trefoil => closed_path(p, trefoil()) - 0.13,
            Novel::Tesseract => {
                // the 4d turn: the inner cube swells out while the outer shrinks in
                let w = 0.5 + 0.5 * (t * 0.8).sin();
                let (outer, inner) = (0.82 - 0.22 * w, 0.4 + 0.22 * w);
                let frame = |p: V, b: f32| {
                    let q = p.abs();
                    let edges = [V(b, b, 0.0), V(b, 0.0, b), V(0.0, b, b)];
                    edges
                        .iter()
                        .map(|edge| {
                            let pick = |axis: f32, value: f32| if axis == 0.0 { value.min(b) } else { b };
                            (q - V(pick(edge.0, q.0), pick(edge.1, q.1), pick(edge.2, q.2))).len() - 0.07
                        })
                        .fold(f32::MAX, f32::min)
                };
                let struts = seg(p.abs(), V(inner, inner, inner), V(outer, outer, outer)) - 0.06;
                frame(p, outer).min(frame(p, inner)).min(struts)
            }
            Novel::Borromean => {
                let ring = |q: V| (len2(len2(q.0, q.2 / 0.5) - 0.95, q.1) - 0.09) * 0.5;
                ring(p).min(ring(V(p.1, p.2, p.0))).min(ring(V(p.2, p.0, p.1)))
            }
            Novel::Hourglass => {
                let glass = (len2(p.0, p.2) - (0.1 + 0.6 * (p.1.abs() / 0.8).powf(0.8))).max(p.1.abs() - 0.8) * 0.7;
                let shell = glass.abs() - 0.04;
                // the sand: falls from the top bulb into the bottom one and back, 0 seam
                let fill = 0.5 - 0.5 * (t * 0.8).cos();
                let sand = glass.max(p.1 - 0.8 + 0.8 * fill).max(-p.1).min(glass.max(p.1 + 0.8 - 0.8 * fill));
                let caps = (len2(p.0, p.2) - 0.82).max((p.1.abs() - 0.9).abs() - 0.07);
                let posts = len2(p.0.abs() - 0.62, p.2.abs() - 0.36).max(p.1.abs() - 0.9) - 0.05;
                shell.min(sand).min(caps).min(posts)
            }
            Novel::Quartz => {
                let crystal = |q: V, h: f32| {
                    let sector = TAU / 6.0;
                    let a = q.2.atan2(q.0).rem_euclid(sector) - sector / 2.0;
                    let side = len2(q.0, q.2) * a.cos() - 0.17;
                    side.max(side + (q.1 - h) * 0.6).max(-q.1)
                };
                let mut d = V(p.0, (p.1 + 0.85) / 0.5, p.2).len() * 0.5 - 0.3;
                for (tilt, turn, h) in [(0.0f32, 0.0f32, 1.4f32), (0.55, 0.4, 1.0), (-0.5, 1.9, 0.9), (0.4, 3.6, 0.75), (-0.35, 5.0, 0.7)] {
                    let q = (p - V(0.0, -0.8, 0.0)).rot_y(turn).rot_z(tilt);
                    d = d.min(crystal(q, h) * 0.8);
                }
                d
            }
            Novel::Crescent => (p.len() - 0.9).max(-(V(p.0 - 0.5, p.1 - 0.1, p.2 + 0.25).len() - 0.82)),
        }
    }
}

/// Every new base, its motions (the geo motion names), in catalog order.
pub fn bases() -> Vec<(Novel, &'static [&'static str])> {
    use Novel::*;
    vec![
        (BlackHole, &["wobble", "spin"]),
        (Dna, &["still"]),
        (DnaTight, &["still"]),
        (Mobius, &["tumble", "wobble"]),
        (Trefoil, &["tumble", "spin"]),
        (Tesseract, &["tumble", "spin"]),
        (Atom, &["wobble", "tumble"]),
        (Virus, &["tumble", "pulse"]),
        (Phage, &["wobble", "spin"]),
        (Jellyfish, &["wobble", "spin"]),
        (Mitosis, &["tumble", "wobble"]),
        (Neuron, &["tumble", "wobble"]),
        (Borromean, &["tumble", "spin"]),
        (Pulsar, &["spin", "tumble"]),
        (Wormhole, &["tumble", "wobble"]),
        (Hourglass, &["snap", "wobble"]),
        (Quartz, &["spin", "wobble"]),
        (Crescent, &["wobble", "roll"]),
    ]
}
