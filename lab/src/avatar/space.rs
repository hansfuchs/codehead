//! Lab only: space bases. Stars, galaxies, planets, small bodies, spacecraft, aliens. Out after
//! a look at 7x4: space telescope (a blob), standing grey alien (a thin stick figure); out on
//! request: comet, ring nebula, ring station, rocket, deep space probe. Read at 7x4: a
//! clear silhouette first; thin parts (jets, booms, rings) ≥ 0.07 thick.

use super::kit::{cone, cylinder, ellipsoid, hash, len2, rbox, seg, smin, sphere_dirs, torus};
use super::sdf::V;
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Space {
    Supernova,
    Sun,
    MilkyWay,
    Comet,
    Asteroid,
    Moon,
    BinaryStar,
    RingNebula,
    Quasar,
    Satellite,
    Station,
    Rocket,
    DysonRings,
    Orrery,
    GasGiant,
    Magnetar,
    RadioDish,
    Probe,
    Lander,
    Capsule,
    Sparkle,
    Eclipse,
    DomeBase,
    PlanetMoon,
    /// A galaxy type (GALAXIES), its disk turning in place.
    Galaxy(u8),
    Ufo,
    UfoBeam,
    GreyHead,
    GreyStanding,
    Mothership,
    NewMoon,
    NewMoonShine,
}

impl Space {
    pub fn name(self) -> String {
        match self {
            Space::Supernova => "supernova",
            Space::Sun => "sun, flares",
            Space::MilkyWay => "milky way",
            Space::Comet => "comet",
            Space::Asteroid => "asteroid",
            Space::Moon => "cratered moon",
            Space::BinaryStar => "binary star",
            Space::RingNebula => "ring nebula",
            Space::Quasar => "quasar",
            Space::Satellite => "satellite",
            Space::Station => "ring station",
            Space::Rocket => "rocket",
            Space::DysonRings => "dyson rings",
            Space::Orrery => "orrery",
            Space::GasGiant => "gas giant",
            Space::Magnetar => "magnetar",
            Space::RadioDish => "radio dish",
            Space::Probe => "deep space probe",
            Space::Lander => "lander",
            Space::Capsule => "capsule",
            Space::Sparkle => "twinkling star",
            Space::Eclipse => "eclipse corona",
            Space::DomeBase => "lunar base",
            Space::PlanetMoon => "planet and moon",
            Space::Galaxy(kind) => GALAXIES[kind as usize % GALAXIES.len()].0,
            Space::Ufo => "ufo",
            Space::UfoBeam => "ufo, tractor beam",
            Space::GreyHead => "grey alien",
            Space::GreyStanding => "grey alien, standing",
            Space::Mothership => "mothership",
            Space::NewMoon => "new moon",
            Space::NewMoonShine => "new moon, earthshine",
        }
        .to_string()
    }

    pub fn dist(self, p: V, t: f32) -> f32 {
        match self {
            Space::Supernova => {
                // 2 shells of debris blow out in turn; each grows from nothing and fades to
                // nothing, so the loop has 0 seam
                let mut d = p.len() - 0.2;
                for shell in 0..2 {
                    let age = (t * 0.3 + shell as f32 * 0.5).fract();
                    let fade = (age * std::f32::consts::PI).sin();
                    let r = 0.3 + 0.75 * age;
                    for (i, dir) in sphere_dirs(14).into_iter().enumerate() {
                        let reach = r * (0.85 + 0.3 * hash(i as u64 + shell * 31));
                        d = d.min((p - dir * reach).len() - 0.17 * fade);
                    }
                    d = d.min(torus(p.rot_x(0.5 + shell as f32), r * 0.95, 0.05 * fade));
                }
                d
            }
            Space::Sun => {
                let mut d = p.len() - 0.66;
                for k in 0..3 {
                    // a prominence: an arc that rises off the surface and falls back
                    let a = k as f32 * TAU / 3.0 + 0.4;
                    let lift = 0.2 + 0.12 * (t * 1.1 + k as f32 * 2.0).sin();
                    let q = (p - V(a.cos(), 0.25 * (k as f32 - 1.0), a.sin()) * 0.66).rot_y(-a);
                    d = d.min(torus(V(q.0, q.2, q.1), lift + 0.05, 0.06).max(-(p.len() - 0.66)));
                }
                d
            }
            Space::MilkyWay => {
                // 2 tall arms over a thin disk: a swirl, face on; a small bulge
                let r = len2(p.0, p.2);
                let a = p.2.atan2(p.0);
                let arm = (2.0 * a - 2.2 * r.max(0.05).ln() - t * 0.5).cos().max(0.0);
                let h = 0.03 + 0.3 * arm * (1.0 - r / 1.1).max(0.0);
                let disk = (p.1.abs() - h).max(r - 1.1).max(0.25 - arm.max((0.45 - r).max(0.0) * 4.0)) * 0.5;
                disk.min(ellipsoid(p, V(0.26, 0.2, 0.26)))
            }
            Space::Comet => {
                let nucleus = (p - V(0.55, 0.3, 0.0)).len() - 0.24;
                // the dust tail: a widening plume away from the sun, it sways
                let q = p - V(0.55, 0.3, 0.0);
                let along = (-q.0 - q.1 * 0.5).max(0.0);
                let sway = 0.08 * (t * 1.2 + along * 3.0).sin();
                let tail = (len2(q.1 + along * 0.55 - sway, q.2) - (0.06 + 0.26 * along)).max(-q.0 - 1.6).max(q.0 - 0.1) * 0.7;
                let ion = seg(p, V(0.55, 0.3, 0.0), V(-0.95, -0.25, 0.0)) - 0.05;
                nucleus.min(tail).min(ion)
            }
            Space::Asteroid => {
                let lumps = 0.11 * (p.0 * 3.1 + 1.0).sin() * (p.1 * 2.7).cos() + 0.07 * (p.2 * 4.3 + p.0 * 2.0).sin();
                let rock = (ellipsoid(p, V(0.95, 0.62, 0.7)) + lumps) * 0.7;
                rock.max(-((p - V(0.35, 0.45, 0.45)).len() - 0.25)).max(-((p - V(-0.5, 0.1, 0.5)).len() - 0.2))
            }
            Space::Moon => {
                let mut d = p.len() - 0.88;
                for (i, dir) in sphere_dirs(7).into_iter().enumerate() {
                    let r = 0.16 + 0.12 * hash(i as u64 + 3);
                    d = d.max(-((p - dir * (0.88 + r * 0.55)).len() - r));
                }
                d
            }
            Space::BinaryStar => {
                let a = t * 1.3;
                let (big, small) = (V(0.45 * a.cos(), 0.0, 0.45 * a.sin()), V(-0.62 * a.cos(), 0.0, -0.62 * a.sin()));
                let stream = seg(p, big, small) - 0.07;
                let disk = torus(p - small, 0.32, 0.05);
                ((p - big).len() - 0.42).min((p - small).len() - 0.18).min(stream).min(disk)
            }
            Space::RingNebula => {
                let shell = len2(len2(p.0, p.2) - 0.68, p.1 * 1.4) - 0.26 - 0.04 * (t * 1.2 + p.0 * 3.0).sin();
                (shell * 0.8).min(p.len() - 0.1)
            }
            Space::Quasar => {
                let r = len2(p.0, p.2);
                let disk = (p.1.abs() - 0.07).max(0.22 - r).max(r - 0.95);
                let jets = (r - 0.07 - 0.03 * (p.1 * 6.0 - t * 5.0).sin().abs()).max(p.1.abs() - 1.15);
                disk.min(jets).min(p.len() - 0.18)
            }
            Space::Satellite => {
                let body = rbox(p, V(0.24, 0.3, 0.24));
                let panels = rbox(V(p.0.abs() - 0.72, p.1, p.2), V(0.42, 0.03, 0.22));
                let struts = seg(V(p.0.abs(), p.1, p.2), V(0.24, 0.0, 0.0), V(0.3, 0.0, 0.0)) - 0.05;
                let dish = (V(p.0, p.1 - 0.75, p.2).len() - 0.3).abs().max(0.55 - p.1).max(p.1 - 0.72) - 0.02;
                body.min(panels).min(struts).min(dish.min(seg(p, V(0.0, 0.3, 0.0), V(0.0, 0.55, 0.0)) - 0.04))
            }
            Space::Station => {
                let ring = torus(p, 0.85, 0.11);
                let hub = cylinder(p, 0.2, 0.22);
                let a = p.2.atan2(p.0);
                let sector = TAU / 4.0;
                let local = a.rem_euclid(sector) - sector / 2.0;
                let r = len2(p.0, p.2);
                let spoke = len2(r * local.sin(), p.1) - 0.05;
                ring.min(hub).min(spoke.max(r - 0.85))
            }
            Space::Rocket => {
                let body = cylinder(p - V(0.0, -0.05, 0.0), 0.2, 0.55);
                let nose = cone(p - V(0.0, 0.5, 0.0), 0.2, 0.5);
                let a = p.2.atan2(p.0);
                let local = a.rem_euclid(TAU / 3.0) - TAU / 6.0;
                let r = len2(p.0, p.2);
                let fins = ((r * local.sin()).abs() - 0.03).max(r - 0.48).max(0.2 - r).max(p.1 + 0.55).max(-p.1 - 0.95);
                let flame = cone(V(p.0, -(p.1 + 0.62), p.2), 0.15, 0.3 + 0.12 * (t * 9.0).sin().abs()).max(-(p.1 + 0.62) - 0.42);
                body.min(nose).min(fins).min(flame)
            }
            Space::DysonRings => {
                let mut d = p.len() - 0.3;
                for (k, tilt) in [0.0f32, 0.8, 1.6, 2.4].iter().enumerate() {
                    let spin = t * (0.6 + 0.2 * k as f32);
                    d = d.min(torus(p.rot_y(*tilt).rot_x(1.2 + 0.2 * k as f32).rot_y(spin), 0.85, 0.05));
                }
                d
            }
            Space::Orrery => {
                let mut d = p.len() - 0.26;
                for (k, r) in [0.5f32, 0.78, 1.05].iter().enumerate() {
                    let a = t * (1.6 - 0.4 * k as f32) + k as f32 * 2.0;
                    d = d.min(torus(p, *r, 0.03)).min((p - V(r * a.cos(), 0.0, r * a.sin())).len() - (0.1 + 0.03 * k as f32));
                }
                d
            }
            Space::GasGiant => {
                let bands = 0.035 * (p.1 * 9.0).sin().abs();
                let storm = (p - V(0.45, -0.25, 0.6).norm() * 0.85).len() - 0.16;
                ((p.len() - 0.85 + bands) * 0.9).max(-storm)
            }
            Space::Magnetar => {
                let mut d = p.len() - 0.28;
                for k in 0..4 {
                    let q = p.rot_y(k as f32 * TAU / 8.0 + t * 0.4);
                    // a field loop: a circle in a vertical plane through both poles
                    d = d.min(len2(len2(q.0.abs() - 0.5, q.1) - 0.52, q.2) - 0.045);
                }
                d
            }
            Space::RadioDish => {
                let q = (p - V(0.0, 0.25, 0.0)).rot_x(-0.6);
                let bowl = ((q.1 - 0.55 * (q.0 * q.0 + q.2 * q.2)).abs() * 0.7 - 0.05).max(len2(q.0, q.2) - 0.8);
                let feed = seg(q, V(0.0, 0.0, 0.0), V(0.0, 0.6, 0.0)) - 0.05;
                let mount = seg(p, V(0.0, 0.2, 0.0), V(0.0, -0.8, 0.0)) - 0.1;
                let base = cylinder(p - V(0.0, -0.9, 0.0), 0.45, 0.1);
                bowl.min(feed).min(mount).min(base)
            }
            Space::Probe => {
                let dish = ((p.1 - 0.5 - 0.35 * (p.0 * p.0 + p.2 * p.2)).abs() * 0.7 - 0.04).max(len2(p.0, p.2) - 0.65);
                let bus = rbox(p - V(0.0, 0.25, 0.0), V(0.2, 0.15, 0.2));
                let boom = seg(p, V(0.0, 0.15, 0.0), V(1.0, -0.7, 0.0)) - 0.04;
                let rtg = seg(p, V(0.0, 0.15, 0.0), V(-0.75, -0.55, 0.3)) - 0.07;
                dish.min(bus).min(boom).min(rtg)
            }
            Space::Lander => {
                let body = rbox(p - V(0.0, 0.05, 0.0), V(0.38, 0.25, 0.38));
                let top = cone(p - V(0.0, 0.3, 0.0), 0.32, 0.4);
                let q = V(p.0.abs(), p.1, p.2.abs());
                let legs = seg(q, V(0.3, -0.1, 0.3), V(0.72, -0.85, 0.72)) - 0.05;
                let pads = cylinder(q - V(0.72, -0.88, 0.72), 0.13, 0.03);
                body.min(top).min(legs).min(pads)
            }
            Space::Capsule => {
                let shell = cone(p - V(0.0, -0.5, 0.0), 0.75, 1.5).max(p.1 - 0.45);
                let shield = cylinder(p - V(0.0, -0.55, 0.0), 0.8, 0.06);
                let window = (p - V(0.0, 0.0, 0.5)).len() - 0.12;
                shell.max(-window).min(shield)
            }
            Space::Sparkle => {
                // a 4 point star in the xy plane, it twinkles
                let k = 1.0 + 0.15 * (t * 3.0).sin();
                let (x, y) = (p.0.abs() / k, p.1.abs() / k);
                let star = (x.sqrt() + y.sqrt() - 1.05_f32.sqrt()).max(p.2.abs() - 0.1 * (1.0 - (x + y) / 1.1).max(0.2));
                (star * 0.5).min(p.len() - 0.16)
            }
            Space::Eclipse => {
                // the dark disk, the corona: rays in the plane facing the camera
                let mut d = p.len() - 0.55;
                for i in 0..12 {
                    let a = i as f32 * TAU / 12.0 + 0.1 * (t * 0.8).sin();
                    let reach = 0.85 + 0.2 * ((i * 7) as f32).sin().abs();
                    d = d.min(seg(p, V(0.55 * a.cos(), 0.55 * a.sin(), 0.0), V(reach * a.cos(), reach * a.sin(), 0.0)) - 0.06);
                }
                d
            }
            Space::DomeBase => {
                let ground = cylinder(p - V(0.0, -0.75, 0.0), 1.05, 0.05);
                let big = (p - V(-0.25, -0.7, 0.0)).len() - 0.55;
                let small = (p - V(0.55, -0.7, 0.2)).len() - 0.32;
                let tube = seg(p, V(-0.25, -0.55, 0.0), V(0.55, -0.55, 0.2)) - 0.1;
                let mast = seg(p, V(-0.25, -0.15, 0.0), V(-0.25, 0.7, 0.0)) - 0.04;
                let dish = (V(p.0 + 0.25, p.1 - 0.85, p.2).len() - 0.22).abs().max(0.8 - p.1) - 0.03;
                ground.min(big.max(-0.7 - p.1)).min(small.max(-0.7 - p.1)).min(tube).min(mast).min(dish)
            }
            Space::PlanetMoon => {
                let a = t * 1.1;
                let moon = (p - V(1.0 * a.cos(), 0.25 * a.sin(), 1.0 * a.sin())).len() - 0.18;
                (p.len() - 0.62).min(moon)
            }
            Space::Galaxy(kind) => galaxy(p, t, &GALAXIES[kind as usize % GALAXIES.len()].1),
            Space::Ufo => saucer(p, t, 1.0),
            Space::UfoBeam => {
                let ship = saucer((p - V(0.0, 0.62, 0.0)) * (1.0 / 0.6), t, 1.0) * 0.6;
                // the beam: a widening shell down to the ground, rings sink through it
                // only while the agent works or thinks: idle, blocked, done: the ship alone
                let busy = super::activity();
                if busy < 0.3 {
                    return ship;
                }
                let y = 0.5 - p.1;
                let radius = 0.18 + 0.42 * (y / 1.6).clamp(0.0, 1.0);
                let beam = ((len2(p.0, p.2) - radius).abs() - 0.035).max(-y).max(y - 1.6);
                let mut rings = f32::MAX;
                for k in 0..2 {
                    let age = (t * 0.45 + k as f32 * 0.5).fract();
                    let ry = 0.5 - age * 1.6;
                    let fade = (age * std::f32::consts::PI).sin();
                    rings = rings.min(torus(p - V(0.0, ry, 0.0), 0.18 + 0.42 * age, 0.06 * fade));
                }
                ship.min(beam).min(rings)
            }
            Space::GreyHead => {
                let cranium = ellipsoid(p - V(0.0, 0.2, 0.0), V(0.62, 0.72, 0.6));
                let chin = ellipsoid(p - V(0.0, -0.42, 0.12), V(0.26, 0.34, 0.3));
                let neck = seg(p, V(0.0, -0.5, -0.05), V(0.0, -1.05, -0.1)) - 0.13;
                // 2 large almond eyes, cut clean through: they read as dark at 7x4
                let eye = |side: f32| {
                    let q = (p - V(0.26 * side, 0.0, 0.0)).rot_z(-0.5 * side);
                    len2(q.0 / 0.26, q.1 / 0.13) * 0.13 - 0.13
                };
                smin(cranium, chin, 0.25).max(-eye(1.0)).max(-eye(-1.0)).min(neck)
            }
            Space::GreyStanding => {
                let head = ellipsoid(p - V(0.0, 0.72, 0.0), V(0.3, 0.36, 0.3));
                let eyes = ellipsoid((p - V(0.13, 0.7, 0.26)).rot_z(-0.4), V(0.12, 0.06, 0.1)).min(ellipsoid((p - V(-0.13, 0.7, 0.26)).rot_z(0.4), V(0.12, 0.06, 0.1)));
                let body = ellipsoid(p - V(0.0, 0.05, 0.0), V(0.2, 0.36, 0.16));
                let sway = 0.05 * (t * 1.1).sin();
                let arms = seg(V(p.0.abs(), p.1, p.2), V(0.16, 0.3, 0.0), V(0.32 + sway, -0.45, 0.05)) - 0.08;
                let legs = seg(V(p.0.abs(), p.1, p.2), V(0.09, -0.25, 0.0), V(0.15, -1.1, 0.0)) - 0.1;
                head.max(-eyes).min(body).min(arms).min(legs)
            }
            Space::Mothership => {
                let a = p.2.atan2(p.0);
                let r = len2(p.0, p.2);
                let hull = ellipsoid(p, V(1.12, 0.2, 1.12));
                // rings of panels, the spire below, lights that run around the rim
                let panels = 0.025 * (r * 14.0).sin().abs() + 0.02 * (a * 16.0).sin().abs();
                let spire = cone(V(p.0, -(p.1 + 0.05), p.2), 0.3, 0.75);
                let tower = cylinder(p - V(0.0, 0.2, 0.0), 0.24, 0.12);
                let lights = (0..12).map(|k| {
                    let la = k as f32 * TAU / 12.0 + t * 0.5;
                    (p - V(1.0 * la.cos(), -0.06, 1.0 * la.sin())).len() - 0.08
                }).fold(f32::MAX, f32::min);
                ((hull + panels) * 0.8).min(spire).min(tower).min(lights)
            }
            Space::NewMoon => {
                // the sliver that is left: a disk less a disk beside it, facing the camera; turned
                // 30° to the left (counterclockwise)
                let p = p.rot_z(-std::f32::consts::FRAC_PI_6);
                let wax = 0.25 + 0.04 * (t * 0.5).sin();
                let sliver = (len2(p.0, p.1) - 0.85).max(-(len2(p.0 - wax, p.1) - 0.82));
                sliver.max(p.2.abs() - 0.14)
            }
            Space::NewMoonShine => {
                let sliver = (len2(p.0, p.1) - 0.85).max(-(len2(p.0 - 0.3, p.1) - 0.82)).max(p.2.abs() - 0.14);
                // the dark face, lit faintly by the earth: its rim, thin
                let rim = len2(len2(p.0, p.1) - 0.85, p.2) - 0.05;
                sliver.min(rim)
            }
        }
    }
}

/// A galaxy: its disk tilted toward the camera by TILT (0: face on, 1.57: edge on), ARMS spiral
/// arms winding by WIND, star knots along them, a BULGE, a BAR, a dust LANE in the disk's mid
/// plane, a RING, a COMPANION at the end of an arm.
struct GalaxyShape {
    tilt: f32,
    arms: f32,
    wind: f32,
    bulge: f32,
    bar: f32,
    lane: bool,
    ring: bool,
    companion: bool,
}

const fn shape(tilt: f32, arms: f32, wind: f32, bulge: f32) -> GalaxyShape {
    GalaxyShape { tilt, arms, wind, bulge, bar: 0.0, lane: false, ring: false, companion: false }
}

const GALAXIES: [(&str, GalaxyShape); 7] = [
    ("grand design spiral", shape(0.35, 2.0, 2.4, 0.34)),
    ("barred spiral", GalaxyShape { bar: 0.55, ..shape(0.3, 2.0, 2.0, 0.3) }),
    ("flocculent spiral", shape(0.45, 4.0, 3.2, 0.28)),
    ("andromeda, inclined", shape(0.85, 2.0, 2.6, 0.36)),
    ("sombrero", GalaxyShape { lane: true, ..shape(1.2, 0.0, 0.0, 0.5) }),
    ("whirlpool and companion", GalaxyShape { companion: true, ..shape(0.3, 2.0, 2.2, 0.32) }),
    ("ring galaxy", GalaxyShape { ring: true, ..shape(0.55, 0.0, 0.0, 0.24) }),
];

fn galaxy(p: V, t: f32, g: &GalaxyShape) -> f32 {
    // the disk in the xz plane, its normal tilted from the camera's axis (+z) by TILT
    let q = p.rot_x(std::f32::consts::FRAC_PI_2 - g.tilt);
    let r = len2(q.0, q.2);
    let a = q.2.atan2(q.0) + t * 0.35;
    let falloff = (1.0 - r / 1.1).max(0.0);
    let arm = if g.arms > 0.0 { (g.arms * a - g.wind * r.max(0.05).ln()).cos().max(0.0) } else { 0.0 };
    // star forming knots: the arms break into clumps
    let knots = 0.65 + 0.35 * (r * 15.0 + a * 3.0).sin();
    // the bar: a band through the middle, turning with the arms
    let turn = -t * 0.35;
    let across = (q.2 * turn.cos() - q.0 * turn.sin()).abs();
    let bar = if r < g.bar { (1.0 - across / 0.14).max(0.0) } else { 0.0 };
    let h = 0.03 + 0.24 * (arm * knots).max(bar) * falloff;
    let floor = if g.arms > 0.0 || g.bar > 0.0 { 0.18 } else { 0.0 };
    let mut disk = if g.arms > 0.0 || g.bar > 0.0 { (q.1.abs() - h).max(r - 1.1).max(floor - (arm * knots).max(bar).max((0.4 - r).max(0.0) * 3.0)) * 0.5 } else { f32::MAX };
    if g.lane {
        // a wide thin disk of dust around the bulge
        disk = disk.min((q.1.abs() - 0.17).max(r - 1.15));
    }
    if g.ring {
        let knot = 0.03 * (a * 9.0).sin();
        disk = disk.min(len2(r - 0.8, q.1 * 1.6) - 0.12 - knot);
    }
    let mut d = disk.min(ellipsoid(q, V(g.bulge, g.bulge * 0.72, g.bulge)));
    if g.lane {
        // the dark lane: the mid plane cut out of the near half, through the bulge too
        d = d.max(-(q.1.abs() - 0.065).max(-p.2));
    }
    if g.companion {
        let c = V(0.95, 0.0, 0.35);
        d = d.min((q - c).len() - 0.2).min(seg(q, V(0.75, 0.0, 0.1), c) - 0.06);
    }
    d
}

/// Stars past the ends of a galaxy's arms (and its halo): sparse points in object space at time
/// T, drawn as single dots over the shape. 0 points: SPACE has 0 trail.
pub fn trail(space: Space, t: f32) -> Vec<V> {
    match space {
        Space::MilkyWay => arm_points(2.0, 2.2, -t * 0.5 / 2.0, 0.0, 0.0, 17),
        Space::Galaxy(kind) => {
            let g = &GALAXIES[kind as usize % GALAXIES.len()].1;
            let tilt = std::f32::consts::FRAC_PI_2 - g.tilt;
            let mut points = if g.arms > 0.0 { arm_points(g.arms, g.wind, -t * 0.35, tilt, g.bar, kind as u64) } else { halo(t, tilt, kind as u64) };
            if g.lane {
                points.retain(|p| p.2 < 0.0 || p.1.abs() > 0.08);
            }
            points
        }
        _ => Vec::new(),
    }
}

/// The arms' continuation from r 0.8 to 1.3, every 0.075, ~1/3 of the points left out (by a
/// hash, fixed per point: 0 flicker), a little scatter across the arm; the disk turned by TURN,
/// tilted by TILT about x (the inverse of the galaxy's own tilt).
fn arm_points(arms: f32, wind: f32, turn: f32, tilt: f32, _bar: f32, seed: u64) -> Vec<V> {
    let mut out = Vec::new();
    for n in 0..arms as usize {
        for step in 0..8 {
            let r = 0.8 + 0.075 * step as f32;
            let key = seed * 1000 + n as u64 * 50 + step as u64;
            // the farther out, the sparser
            if hash(key) < 0.12 + 0.06 * step as f32 {
                continue;
            }
            let a = (wind * r.ln() + TAU * n as f32) / arms + turn + 0.12 * (hash(key + 7) - 0.5);
            let q = V(r * a.cos(), 0.04 * (hash(key + 3) - 0.5), r * a.sin());
            out.push(q.rot_x(-tilt));
        }
    }
    out
}

/// A sparse halo of stars, r 0.95 to 1.25, turning slowly.
fn halo(t: f32, tilt: f32, seed: u64) -> Vec<V> {
    (0..10)
        .map(|k| {
            let key = seed * 100 + k;
            let a = TAU * hash(key) - t * 0.2;
            let r = 0.95 + 0.3 * hash(key + 1);
            V(r * a.cos(), 0.05 * (hash(key + 2) - 0.5), r * a.sin()).rot_x(-tilt)
        })
        .collect()
}

/// A saucer: a lens hull, a dome, lights under the rim that run around. SCALE: 1.
fn saucer(p: V, t: f32, scale: f32) -> f32 {
    // tilted toward the camera: the dome and the top of the hull show
    let q = (p * (1.0 / scale)).rot_x(0.45);
    let hull = ellipsoid(q, V(1.05, 0.17, 1.05));
    let dome = ellipsoid(q - V(0.0, 0.12, 0.0), V(0.45, 0.42, 0.45));
    let lights = (0..8)
        .map(|k| {
            let a = k as f32 * TAU / 8.0 + t * 0.9;
            (q - V(0.75 * a.cos(), -0.15, 0.75 * a.sin())).len() - 0.12
        })
        .fold(f32::MAX, f32::min);
    hull.min(dome).min(lights) * scale
}

/// Every space base and its motions (geo motion names).
pub fn bases() -> Vec<(Space, &'static [&'static str])> {
    use Space::*;
    vec![
        (Supernova, &["tumble", "spin"]),
        (Sun, &["spin", "wobble"]),
        (MilkyWay, &["tumble", "wobble"]),
        (Asteroid, &["tumble", "roll"]),
        (Moon, &["spin", "tumble"]),
        (BinaryStar, &["wobble", "tumble"]),
        (Quasar, &["tumble", "wobble"]),
        (Satellite, &["tumble", "spin"]),
        (DysonRings, &["tumble", "spin"]),
        (Orrery, &["wobble", "tumble"]),
        (GasGiant, &["spin", "wobble"]),
        (Magnetar, &["tumble", "spin"]),
        (RadioDish, &["spin", "wobble"]),
        (Lander, &["spin", "wobble"]),
        (Capsule, &["wobble", "tumble"]),
        (Sparkle, &["wobble", "spin"]),
        (Eclipse, &["wobble", "spin"]),
        (DomeBase, &["spin", "wobble"]),
        (PlanetMoon, &["wobble", "tumble"]),
        (Galaxy(0), &["still", "wobble"]),
        (Galaxy(1), &["still", "wobble"]),
        (Galaxy(2), &["still", "wobble"]),
        (Galaxy(3), &["still"]),
        (Galaxy(4), &["wobble"]),
        (Galaxy(5), &["still", "wobble"]),
        (Galaxy(6), &["still", "wobble"]),
        (Ufo, &["wobble", "spin"]),
        (UfoBeam, &["wobble", "spin"]),
        (GreyHead, &["wobble"]),
        (Mothership, &["wobble", "spin"]),
        (NewMoon, &["still", "wobble"]),
        (NewMoonShine, &["still", "wobble"]),
    ]
}

