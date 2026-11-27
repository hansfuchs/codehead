//! Lab only: bio bases. Microbes, cells, sea life, plants, fungi. Read at 7x4: a clear
//! silhouette first, inner detail only where it is ≥ 1 dot thick.

use super::kit::{cone, cylinder, ellipsoid, hash, len2, path, rbox, seg, smin, sphere_dirs, torus};
use super::sdf::V;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Bio {
    Mycelium,
    MyceliumMushroom,
    Coral,
    BloodCell,
    Antibody,
    Bacillus,
    Spirillum,
    Amoeba,
    Tardigrade,
    Urchin,
    Starfish,
    Anemone,
    Octopus,
    Tree,
    Leaf,
    Dandelion,
    CellCutaway,
    Morula,
    Chromosome,
    Adenovirus,
    Ebola,
    Synapse,
    Mitochondrion,
    Nematode,
    Kelp,
    Diatom,
    Cocci,
    PollenGrain,
    PineCone,
    Brain,
    Heart,
    LotusPod,
    Honeycomb,
    Volvox,
}

/// A branching tree of tubes: (from, to, radius).
type Branches = Vec<(V, V, f32)>;

fn grow(out: &mut Branches, seed: u64, from: V, dir: V, len: f32, radius: f32, depth: u32, spread: f32) {
    let to = from + dir * len;
    out.push((from, to, radius));
    if depth == 0 {
        return;
    }
    for k in 0..2u64 {
        let s = seed * 7 + k * 131 + depth as u64 * 17;
        let jitter = V(hash(s) - 0.5, hash(s + 1) - 0.5, hash(s + 2) - 0.5) * (2.0 * spread);
        let side = if k == 0 { 1.0 } else { -1.0 };
        // apart: each child bends away from the other, across the parent (any parent, upright too)
        let axis = if depth % 2 == 0 { V(0.0, 0.0, 1.0) } else { V(1.0, 0.0, 0.0) };
        let across = V(dir.1 * axis.2 - dir.2 * axis.1, dir.2 * axis.0 - dir.0 * axis.2, dir.0 * axis.1 - dir.1 * axis.0);
        let bend = across.norm() * (side * spread * 1.4);
        let next = (dir + jitter + bend).norm();
        grow(out, s, to, next, len * 0.68, radius * 0.78, depth - 1, spread);
    }
}

fn tubes(p: V, list: &[(V, V, f32)]) -> f32 {
    list.iter().map(|(a, b, r)| seg(p, *a, *b) - r).fold(f32::MAX, f32::min)
}

fn mycelium() -> &'static [(V, V, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();
    NET.get_or_init(|| {
        let mut out = Vec::new();
        for (i, dir) in sphere_dirs(5).into_iter().enumerate() {
            grow(&mut out, 11 + i as u64, V(0.0, 0.0, 0.0), dir, 0.42, 0.075, 2, 0.6);
        }
        out
    })
}

fn roots() -> &'static [(V, V, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();
    NET.get_or_init(|| {
        let mut out = Vec::new();
        for i in 0..4 {
            let a = i as f32 * TAU / 4.0 + 0.4;
            grow(&mut out, 31 + i as u64, V(0.0, -0.35, 0.0), V(a.cos(), -0.55, a.sin()).norm(), 0.38, 0.06, 2, 0.5);
        }
        out
    })
}

fn coral() -> &'static [(V, V, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();
    NET.get_or_init(|| {
        let mut out = Vec::new();
        grow(&mut out, 5, V(0.0, -1.1, 0.0), V(0.0, 1.0, 0.0), 0.75, 0.16, 3, 0.4);
        out
    })
}

fn tree() -> &'static [(V, V, f32)] {
    static NET: std::sync::OnceLock<Branches> = std::sync::OnceLock::new();
    NET.get_or_init(|| {
        let mut out = Vec::new();
        grow(&mut out, 9, V(0.0, -1.1, 0.0), V(0.0, 1.0, 0.0), 0.7, 0.12, 3, 0.5);
        out
    })
}

impl Bio {
    pub fn name(self) -> String {
        match self {
            Bio::Mycelium => "mycelium",
            Bio::MyceliumMushroom => "mushroom on mycelium",
            Bio::Coral => "staghorn coral",
            Bio::BloodCell => "red blood cell",
            Bio::Antibody => "antibody",
            Bio::Bacillus => "bacillus",
            Bio::Spirillum => "spirillum",
            Bio::Amoeba => "amoeba",
            Bio::Tardigrade => "tardigrade",
            Bio::Urchin => "sea urchin",
            Bio::Starfish => "starfish",
            Bio::Anemone => "sea anemone",
            Bio::Octopus => "octopus",
            Bio::Tree => "tree",
            Bio::Leaf => "leaf",
            Bio::Dandelion => "dandelion clock",
            Bio::CellCutaway => "cell, cut open",
            Bio::Morula => "morula",
            Bio::Chromosome => "chromosome",
            Bio::Adenovirus => "adenovirus",
            Bio::Ebola => "filovirus",
            Bio::Synapse => "synapse",
            Bio::Mitochondrion => "mitochondrion",
            Bio::Nematode => "nematode",
            Bio::Kelp => "kelp",
            Bio::Diatom => "diatom",
            Bio::Cocci => "staphylococci",
            Bio::PollenGrain => "pollen grain",
            Bio::PineCone => "pine cone",
            Bio::Brain => "brain",
            Bio::Heart => "heart",
            Bio::LotusPod => "lotus seed pod",
            Bio::Honeycomb => "honeycomb",
            Bio::Volvox => "volvox colony",
        }
        .to_string()
    }

    pub fn dist(self, p: V, t: f32) -> f32 {
        match self {
            Bio::Mycelium => {
                let pulse = 1.0 + 0.04 * (t * 1.5).sin();
                (tubes(p * (1.0 / pulse), mycelium()) * pulse).min(p.len() - 0.2)
            }
            Bio::MyceliumMushroom => {
                let cap = ellipsoid(p - V(0.0, 0.45, 0.0), V(0.62, 0.34, 0.62)).max(0.38 - p.1);
                let stem = cylinder(p - V(0.0, 0.05, 0.0), 0.14, 0.4);
                cap.min(stem).min(tubes(p, roots()))
            }
            Bio::Coral => tubes(p, coral()) * 0.9,
            Bio::BloodCell => {
                // a biconcave disc: a fat ring, the middle a thin membrane
                let ring = torus(p, 0.55, 0.28);
                let middle = cylinder(p, 0.6, 0.1);
                smin(ring, middle, 0.12)
            }
            Bio::Antibody => {
                let stem = seg(p, V(0.0, -0.95, 0.0), V(0.0, -0.05, 0.0)) - 0.17;
                let left = seg(p, V(-0.08, 0.0, 0.0), V(-0.72, 0.85, 0.0)) - 0.17;
                let right = seg(p, V(0.08, 0.0, 0.0), V(0.72, 0.85, 0.0)) - 0.17;
                stem.min(left).min(right)
            }
            Bio::Bacillus => {
                let body = seg(p, V(-0.55, 0.15, 0.0), V(0.55, 0.15, 0.0)) - 0.3;
                let mut tails = f32::MAX;
                for k in 0..3 {
                    let points: Vec<V> = (0..10)
                        .map(|i| {
                            let x = 0.7 + i as f32 * 0.06;
                            let along = i as f32 / 9.0;
                            V(x, 0.15 - along * 0.9 + 0.1 * k as f32, 0.15 * (along * 9.0 - t * 6.0 + k as f32 * 2.0).sin())
                        })
                        .collect();
                    tails = tails.min(path(p, &points) - 0.05);
                }
                body.min(tails)
            }
            Bio::Spirillum => {
                let a = p.0 * 4.0 + t * 2.0;
                let c = V(p.0, 0.38 * a.cos(), 0.38 * a.sin());
                ((p - c).len() * 0.55 - 0.13).max(p.0.abs() - 1.0)
            }
            Bio::Amoeba => {
                let p = p * (1.0 / 1.35);
                let mut d = ellipsoid(p, V(0.55, 0.42, 0.5));
                for k in 0..4 {
                    let a = k as f32 * TAU / 4.0 + 0.3 * (t * 0.7 + k as f32).sin();
                    let reach = 0.65 + 0.25 * (t * 0.9 + k as f32 * 1.7).sin();
                    d = smin(d, seg(p, V(0.0, 0.0, 0.0), V(a.cos() * reach, 0.15 * (k as f32).sin(), a.sin() * reach)) - 0.16, 0.18);
                }
                d * 1.35
            }
            Bio::Tardigrade => {
                let body = ellipsoid(p - V(0.0, 0.1, 0.0), V(1.0, 0.4, 0.45));
                let head = ellipsoid(p - V(0.95, 0.12, 0.0), V(0.25, 0.27, 0.27));
                let mut legs = f32::MAX;
                for i in 0..4 {
                    let x = -0.66 + i as f32 * 0.44;
                    let step = 0.08 * (t * 4.0 + i as f32 * 1.6).sin();
                    for side in [-1.0, 1.0] {
                        legs = legs.min(seg(p, V(x, -0.05, side * 0.25), V(x + step, -0.5, side * 0.32)) - 0.11);
                    }
                }
                smin(body, head, 0.1).min(legs)
            }
            Bio::Urchin => {
                let mut d = p.len() - 0.45;
                for dir in sphere_dirs(26) {
                    d = d.min(seg(p, dir * 0.4, dir * 1.12) - 0.045);
                }
                d
            }
            Bio::Starfish => {
                // upright, facing the camera
                let p = p.rot_x(std::f32::consts::FRAC_PI_2 - 0.3);
                let r = len2(p.0, p.2);
                let a = p.2.atan2(p.0);
                let sector = TAU / 5.0;
                let local = (a + t * 0.2).rem_euclid(sector) - sector / 2.0;
                let arm = (r * local.sin()).abs() - 0.26 * (1.0 - r / 1.1).max(0.05);
                arm.max(r - 1.1).max(p.1.abs() - 0.14 * (1.0 - r / 1.2).max(0.3)) * 0.8
            }
            Bio::Anemone => {
                let column = cylinder(p - V(0.0, -0.55, 0.0), 0.36, 0.4);
                let disk = cylinder(p - V(0.0, -0.13, 0.0), 0.5, 0.05);
                let mut arms = f32::MAX;
                for i in 0..10 {
                    let a = i as f32 * TAU / 10.0;
                    let sway = 0.12 * (t * 1.8 + i as f32).sin();
                    let base = V(0.42 * a.cos(), -0.1, 0.42 * a.sin());
                    let tip = V(0.75 * a.cos() + sway, 0.8, 0.75 * a.sin());
                    arms = arms.min(seg(p, base, tip) - 0.06);
                }
                column.min(disk).min(arms)
            }
            Bio::Octopus => {
                let head = ellipsoid(p - V(0.0, 0.45, 0.0), V(0.42, 0.5, 0.42));
                let mut arms = f32::MAX;
                for i in 0..8 {
                    let a = i as f32 * TAU / 8.0;
                    let points: Vec<V> = (0..7)
                        .map(|k| {
                            let along = k as f32 / 6.0;
                            let curl = along * 2.2 + 0.4 * (t * 1.6 + i as f32).sin();
                            let reach = 0.25 + 0.6 * along;
                            V(reach * (a + curl * 0.3).cos(), 0.05 - along * 0.95 + 0.25 * along * along * curl.sin(), reach * (a + curl * 0.3).sin())
                        })
                        .collect();
                    arms = arms.min(path(p, &points) - 0.07);
                }
                smin(head, arms, 0.12)
            }
            Bio::Tree => {
                let canopy = tree().iter().filter(|branch| branch.2 < 0.06).map(|(_, b, _)| (p - *b).len() - 0.2).fold(f32::MAX, f32::min);
                tubes(p, tree()).min(canopy)
            }
            Bio::Leaf => {
                let q = p.rot_z(0.5);
                let width = 0.5 * (1.0 - (q.1 / 1.0).powi(2)).max(0.0).sqrt();
                let curl = 0.12 * (q.0 * 2.0).powi(2) + 0.05 * (t * 1.2).sin() * q.1;
                let blade = ((q.2 - curl).abs() - 0.05).max(q.0.abs() - width).max(q.1.abs() - 1.0);
                let stalk = seg(q, V(0.0, -1.0, 0.0), V(0.0, -1.2, 0.0)) - 0.05;
                let rib = seg(q, V(0.0, -1.0, 0.0), V(0.0, 0.9, 0.0)) - 0.06;
                blade.min(stalk).min(rib) * 0.8
            }
            Bio::Dandelion => {
                let stem = seg(p, V(0.0, -1.15, 0.0), V(0.0, 0.0, 0.0)) - 0.05;
                let mut d = (p.len() - 0.14).min(stem);
                for dir in sphere_dirs(18) {
                    d = d.min(seg(p, dir * 0.12, dir * 0.78) - 0.025).min((p - dir * 0.85).len() - 0.11);
                }
                d
            }
            Bio::CellCutaway => {
                // the shell with a quarter cut out (x > 0, z > 0): nucleus and an organelle show
                let shell = (p.len() - 0.9).abs() - 0.06;
                let outside_cut = (-p.0).max(-p.2);
                let nucleus = (p - V(0.1, 0.05, 0.1)).len() - 0.36;
                let organelle = ellipsoid(p - V(-0.4, -0.35, 0.2), V(0.25, 0.12, 0.12));
                shell.max(-outside_cut).min(nucleus).min(organelle)
            }
            Bio::Morula => {
                let mut d = f32::MAX;
                for (i, dir) in sphere_dirs(12).into_iter().enumerate() {
                    let wobble = 0.03 * (t * 1.5 + i as f32).sin();
                    d = smin(d, (p - dir * (0.55 + wobble)).len() - 0.36, 0.06);
                }
                d
            }
            Bio::Chromosome => {
                let q = p.rot_z(0.15 * (t * 0.8).sin());
                let arm = |a: V, b: V| seg(q, a, b) - 0.19;
                arm(V(-0.55, 0.95, 0.0), V(0.0, 0.0, 0.0)).min(arm(V(0.55, 0.95, 0.0), V(0.0, 0.0, 0.0))).min(arm(V(-0.5, -0.95, 0.0), V(0.0, 0.0, 0.0))).min(arm(V(0.5, -0.95, 0.0), V(0.0, 0.0, 0.0))).max(-(q.len() - 0.1)).min(q.len() - 0.18)
            }
            Bio::Adenovirus => {
                let phi = std::f32::consts::GOLDEN_RATIO;
                let k = 1.0 / phi;
                let normals = [V(1.0, 1.0, 1.0), V(-1.0, 1.0, 1.0), V(1.0, -1.0, 1.0), V(1.0, 1.0, -1.0), V(0.0, k, phi), V(0.0, k, -phi), V(k, phi, 0.0), V(-k, phi, 0.0), V(phi, 0.0, k), V(-phi, 0.0, k)];
                let capsid = normals.iter().map(|n| p.dot(n.norm()).abs()).fold(f32::MIN, f32::max) - 0.55;
                let vertices = [V(0.0, 1.0, phi), V(0.0, -1.0, phi), V(0.0, 1.0, -phi), V(0.0, -1.0, -phi), V(1.0, phi, 0.0), V(-1.0, phi, 0.0), V(1.0, -phi, 0.0), V(-1.0, -phi, 0.0), V(phi, 0.0, 1.0), V(-phi, 0.0, 1.0), V(phi, 0.0, -1.0), V(-phi, 0.0, -1.0)];
                let mut fibers = f32::MAX;
                for v in vertices {
                    let dir = v.norm();
                    fibers = fibers.min(seg(p, dir * 0.6, dir * 1.0) - 0.035).min((p - dir * 1.05).len() - 0.1);
                }
                capsid.min(fibers)
            }
            Bio::Ebola => {
                // a long thread with a shepherd's crook end
                let points: Vec<V> = (0..18)
                    .map(|i| {
                        let along = i as f32 / 17.0;
                        let hook = (along - 0.65).max(0.0) / 0.35;
                        let a = hook * PI * 1.6;
                        let sway = 0.08 * (t * 1.4 + along * 6.0).sin();
                        if hook > 0.0 { V(0.35 - 0.35 * a.cos() + sway, 0.55 + 0.35 * a.sin(), 0.0) } else { V(-0.3 + sway + 0.25 * (along * 5.0).sin(), -1.0 + along * 2.4, 0.15 * (along * 4.0).cos()) }
                    })
                    .collect();
                path(p, &points) - 0.1
            }
            Bio::Synapse => {
                let pre = ellipsoid(p - V(0.0, 0.5, 0.0), V(0.55, 0.42, 0.5)).max(0.18 - p.1);
                let post = ellipsoid(p - V(0.0, -0.55, 0.0), V(0.6, 0.4, 0.55)).max(p.1 + 0.25);
                let axon = seg(p, V(0.0, 0.5, 0.0), V(0.1, 1.15, 0.0)) - 0.12;
                let dendrite = seg(p, V(0.0, -0.55, 0.0), V(-0.15, -1.15, 0.0)) - 0.12;
                // vesicles crossing the gap
                let mut vesicles = f32::MAX;
                for k in 0..3 {
                    let y = 0.15 - ((t * 0.8 + k as f32 / 3.0).fract()) * 0.35;
                    vesicles = vesicles.min((p - V(-0.3 + 0.3 * k as f32, y, 0.0)).len() - 0.07);
                }
                pre.min(post).min(axon).min(dendrite).min(vesicles)
            }
            Bio::Mitochondrion => {
                // the near half cut away: the cristae, folds across the inside, show
                let outer = ellipsoid(p, V(1.0, 0.48, 0.5));
                let shell = (outer.abs() - 0.05).max(p.2);
                let folds = (outer + 0.08).max((p.0 * 4.0).sin().abs() * 0.25 - 0.06).max(p.2);
                shell.min(folds)
            }
            Bio::Nematode => {
                let points: Vec<V> = (0..16)
                    .map(|i| {
                        let along = i as f32 / 15.0;
                        V(-1.0 + along * 2.0, 0.35 * (along * 7.0 - t * 3.0).sin(), 0.2 * (along * 5.0 - t * 2.0).cos())
                    })
                    .collect();
                let taper = |q: V| {
                    let along = ((q.0 + 1.0) / 2.0).clamp(0.0, 1.0);
                    0.13 * (along * PI).sin().max(0.35)
                };
                path(p, &points) - taper(p)
            }
            Bio::Kelp => {
                let mut d = f32::MAX;
                for k in 0..3 {
                    let x0 = -0.45 + 0.45 * k as f32;
                    let points: Vec<V> = (0..9)
                        .map(|i| {
                            let along = i as f32 / 8.0;
                            V(x0 + 0.22 * (along * 4.0 + t * 1.3 + k as f32).sin() * along, -1.1 + along * (2.0 - 0.3 * k as f32), 0.1 * (k as f32 - 1.0))
                        })
                        .collect();
                    d = d.min(path(p, &points) - 0.09);
                }
                d
            }
            Bio::Diatom => {
                // tilted toward the camera, 0 turn: its middle boils, as busy as the agent
                let p = p.rot_x(0.75).rot_z(0.2);
                let r = len2(p.0, p.2);
                let a = p.2.atan2(p.0);
                let rib = 0.025 * (a * 12.0).cos().max(0.0);
                let busy = super::activity();
                let noise = ((p.0 * 9.0 + t * 7.0).sin() * (p.2 * 8.0 - t * 5.0).sin() + (p.0 * 5.0 - p.2 * 6.0 + t * 9.0).sin() * 0.6) * busy;
                let middle = (0.48 - r).max(0.0) / 0.48;
                let pill = cylinder(p, 0.95, 0.18 + rib + 0.14 * noise * middle);
                let rim = torus(p, 0.95, 0.12);
                (pill * 0.7).min(rim).max(r - 1.1)
            }
            Bio::Cocci => {
                // a grape bunch of round cells
                let mut d = f32::MAX;
                for (i, dir) in sphere_dirs(9).into_iter().enumerate() {
                    let r = 0.3 + 0.05 * hash(i as u64);
                    let at = dir * (0.5 + 0.1 * hash(i as u64 + 7)) + V(0.0, 0.03 * (t * 1.2 + i as f32).sin(), 0.0);
                    d = d.min((p - at).len() - r);
                }
                d.min(p.len() - 0.32)
            }
            Bio::PollenGrain => {
                // a ball packed with short cones and pits between them
                let mut d = p.len() - 0.68;
                for dir in sphere_dirs(30) {
                    let along = p.dot(dir);
                    let off = (p - dir * along).len();
                    d = d.min((off - 0.16 * (1.0 - (along - 0.6) / 0.38)).max(0.6 - along).max(along - 0.98) * 0.7);
                }
                d
            }
            Bio::PineCone => {
                // an egg of overlapping scales on a spiral
                let egg = ellipsoid(p - V(0.0, 0.05, 0.0), V(0.66, 1.0, 0.66));
                let a = p.2.atan2(p.0);
                let scales = ((a * 5.0 + p.1 * 9.0).sin() * (a * 5.0 - p.1 * 9.0).sin()).max(0.0) * 0.1;
                (egg + scales) * 0.8
            }
            Bio::Brain => {
                // 2 hemispheres, a deep fissure between them, folds (gyri) all over
                let lobes = ellipsoid(V(p.0.abs() - 0.42, p.1, p.2), V(0.5, 0.62, 0.92));
                let folds = 0.05 * ((p.0 * 7.0).sin() * (p.2 * 6.0 + p.1 * 4.0).sin() + (p.1 * 8.0 - p.2 * 3.0).sin()).abs();
                let stem = seg(p, V(0.0, -0.3, -0.2), V(0.0, -0.95, -0.35)) - 0.16;
                ((lobes + folds) * 0.8).max(-(p.0.abs() - 0.03)).min(stem)
            }
            Bio::Heart => {
                // anatomical: the muscle, aorta and vessels on top; it beats
                let beat = 1.0 + 0.07 * (t * 5.0).sin().max(0.0).powi(4);
                let q = p * (1.0 / beat);
                let muscle = smin(ellipsoid(q - V(-0.15, -0.15, 0.0), V(0.55, 0.72, 0.55)), ellipsoid(q - V(0.3, 0.05, 0.05), V(0.42, 0.55, 0.48)), 0.2);
                let aorta = seg(q, V(0.0, 0.3, 0.0), V(0.05, 0.85, 0.0)).min(seg(q, V(0.05, 0.85, 0.0), V(-0.45, 0.85, 0.0))) - 0.15;
                let vessels = seg(q, V(0.25, 0.35, 0.1), V(0.6, 0.95, 0.15)) - 0.1;
                muscle.min(aorta).min(vessels) * beat
            }
            Bio::LotusPod => {
                // a cone, its flat top face full of seed holes
                let pod = cone(V(p.0, -(p.1 - 0.45), p.2), 0.85, 1.3).max(p.1 - 0.45);
                let mut holes = f32::MAX;
                for k in 0..7 {
                    let at = if k == 0 { V(0.0, 0.45, 0.0) } else { let a = k as f32 * TAU / 6.0; V(0.5 * a.cos(), 0.45, 0.5 * a.sin()) };
                    holes = holes.min((p - at).len() - 0.15);
                }
                let stalk = seg(p, V(0.0, -0.8, 0.0), V(0.0, -1.15, 0.0)) - 0.09;
                pod.max(-holes).min(stalk)
            }
            Bio::Honeycomb => {
                // a slab of hexagonal cells, open toward the camera
                let slab = rbox(p, V(0.95, 0.85, 0.3));
                let (sx, sy) = (0.42, 0.364);
                let row = (p.1 / sy).round();
                let shift = if (row as i32).rem_euclid(2) == 1 { sx / 2.0 } else { 0.0 };
                let col = ((p.0 - shift) / sx).round();
                let c = V(p.0 - shift - col * sx, p.1 - row * sy, 0.0);
                let sector = TAU / 6.0;
                let a = c.1.atan2(c.0).rem_euclid(sector) - sector / 2.0 + PI / 6.0;
                let cell = len2(c.0, c.1) * a.cos() - 0.15;
                slab.max(-(cell.max(-(p.2 - 0.05))))
            }
            Bio::Volvox => {
                // a hollow ball of cells, daughter colonies inside
                let shell = (p.len() - 0.9).abs() - 0.07;
                let bumps = sphere_dirs(40).into_iter().map(|dir| (p - dir * 0.9).len() - 0.09).fold(f32::MAX, f32::min);
                let mut daughters = f32::MAX;
                for k in 0..3 {
                    let a = k as f32 * TAU / 3.0 + t * 0.3;
                    daughters = daughters.min((p - V(0.4 * a.cos(), 0.15 * (k as f32 - 1.0), 0.4 * a.sin())).len() - 0.22);
                }
                // the near quarter open: the daughters show
                shell.min(bumps).max(-(p.2 - 0.35)).min(daughters)
            }
        }
    }
}

/// Every bio base and its motions (geo motion names).
pub fn bases() -> Vec<(Bio, &'static [&'static str])> {
    use Bio::*;
    vec![
        (Mycelium, &["tumble", "spin"]),
        (MyceliumMushroom, &["spin", "wobble"]),
        (Coral, &["spin", "wobble"]),
        (BloodCell, &["tumble"]),
        (Antibody, &["wobble", "spin"]),
        (Bacillus, &["wobble", "spin"]),
        (Spirillum, &["spin", "wobble"]),
        (Amoeba, &["tumble", "wobble"]),
        (Tardigrade, &["spin", "wobble"]),
        (Urchin, &["tumble", "spin"]),
        (Anemone, &["spin", "wobble"]),
        (Octopus, &["spin", "wobble"]),
        (Tree, &["spin", "wobble"]),
        (Leaf, &["wobble"]),
        (Dandelion, &["spin", "wobble"]),
        (Morula, &["tumble", "pulse"]),
        (Chromosome, &["wobble", "spin"]),
        (Adenovirus, &["tumble", "spin"]),
        (Mitochondrion, &["tumble", "wobble"]),
        (Diatom, &["still"]),
        (Cocci, &["tumble", "wobble"]),
        (PollenGrain, &["tumble", "spin"]),
        (PineCone, &["spin", "wobble"]),
        (Brain, &["wobble", "spin"]),
        (Heart, &["wobble", "spin"]),
        (LotusPod, &["wobble", "spin"]),
        (Honeycomb, &["wobble", "spin"]),
        (Volvox, &["tumble", "wobble"]),
    ]
}

