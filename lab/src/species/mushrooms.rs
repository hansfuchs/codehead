//! Mushrooms: 10 real species, told apart by silhouette, proportion and texture alone (0 eyes,
//! 0 faces). Stippled like GEO A: light from the top left, caps dense, gills striped, stems
//! sparse. Motion: a slow light sweep over the body, spores drift from the gills (working:
//! many, thinking: few, idle: now and then).

use super::{Frame, Kind, Motion, Sprite, ell, poly, sprite};
use crate::glyph::Rgb;
use crate::regi::hash;

/// Spores: from x, to x, at y, the way they go (1 down, -1 up).
type Spores = (f32, f32, f32, f32);

struct Species {
    name: &'static str,
    about: &'static str,
    draw: fn(&mut Frame),
    spores: Spores,
    color: Rgb,
}

/// A stem from (CX, TOP) to BOTTOM, WIDTH dots wide: darker on its right (away from the light).
fn stem(frame: &mut Frame, cx: f32, top: f32, bottom: f32, width: f32, tone: f32) {
    frame.paint(|x, y| (x - cx).abs() <= width / 2.0 && y >= top && y <= bottom, |x, _| tone - 0.08 * (x - cx) / width);
}

/// Gills: vertical stripes under a cap from X0 to X1, rows Y0..Y1.
fn gills(frame: &mut Frame, (x0, x1): (f32, f32), (y0, y1): (f32, f32)) {
    frame.paint(|x, y| x >= x0 && x <= x1 && y >= y0 && y <= y1, |x, _| if (x as i32) % 2 == 0 { 0.4 } else { 0.08 });
}

/// A dome: the top half of an ellipse, lit from the top left.
fn dome(frame: &mut Frame, (cx, cy, rx, ry): (f32, f32, f32, f32), tone: f32) {
    frame.paint(|x, y| y <= cy && ell(x, y, cx, cy, rx, ry) <= 1.0, |x, y| tone + 0.12 * ((cy - y) / ry) - 0.06 * ((x - cx) / rx));
}

/// Holes in the body where the seeded hash is under CHANCE (warts, scales, pebbles).
fn speckle(frame: &mut Frame, area: impl Fn(f32, f32) -> bool, seed: u64, chance: f32) {
    frame.clear(|x, y| area(x, y) && hash(seed + (y as u64) * 31 + x as u64) < chance);
}

fn fly_agaric(frame: &mut Frame) {
    stem(frame, 7.0, 7.0, 13.5, 2.4, 0.32);
    frame.paint(|x, y| ell(x, y, 7.0, 9.4, 2.4, 0.8) <= 1.0, |_, _| 0.42);
    frame.paint(|x, y| ell(x, y, 7.0, 14.2, 2.4, 1.3) <= 1.0, |_, _| 0.36);
    frame.clear(|_, y| (y - 13.6).abs() < 0.4);
    gills(frame, (1.5, 12.5), (6.8, 7.0));
    dome(frame, (7.0, 6.6, 6.4, 4.2), 0.55);
    speckle(frame, |x, y| y <= 6.0 && ell(x, y, 7.0, 6.6, 5.6, 3.6) <= 1.0, 11, 0.16);
}

fn porcini(frame: &mut Frame) {
    frame.paint(|x, y| ell(x, y, 7.0, 11.8, 3.3, 3.6) <= 1.0, |x, _| 0.36 - 0.03 * (x - 7.0));
    frame.clear(|x, y| ell(x, y, 7.0, 11.8, 2.6, 3.0) <= 1.0 && (x as i32 + y as i32) % 4 == 0 && (x as i32 - y as i32).rem_euclid(4) == 0);
    frame.paint(|x, y| (7.6..8.4).contains(&y) && ell(x, y, 7.0, 7.6, 5.8, 1.0) <= 1.0, |_, _| 0.2);
    dome(frame, (7.0, 7.6, 6.2, 5.2), 0.62);
}

fn morel(frame: &mut Frame) {
    stem(frame, 7.0, 9.5, 14.5, 4.2, 0.22);
    frame.paint(|x, y| y <= 10.0 && ell(x, y, 7.0, 7.2, 3.9, 6.6) <= 1.0, |x, y| 0.62 - 0.05 * (x - 7.0) + 0.04 * (7.0 - y) / 6.6);
    // the pits: a honeycomb, each row of pits offset
    frame.clear(|x, y| {
        let row = (y as i32) / 2;
        y <= 9.5 && ell(x, y, 7.0, 7.2, 3.3, 6.0) <= 1.0 && (y as i32) % 2 == 1 && (x as i32 + row) % 2 == 0
    });
}

fn chanterelle(frame: &mut Frame) {
    let rim = |x: f32| 3.6 + 0.7 * (x * 1.3).sin();
    let funnel = |x: f32, y: f32| {
        let half = 6.0 - (y - 4.0).max(0.0) * 0.62;
        y >= rim(x) && y <= 11.0 && (x - 7.0).abs() <= half.max(1.4)
    };
    frame.paint(funnel, |x, y| if y > rim(x) + 1.2 && (x as i32) % 2 == 0 { 0.5 } else { 0.14 });
    // the top of the cap: a shallow dip seen from the side
    frame.paint(|x, y| y >= rim(x) && y < rim(x) + 1.2 && (x - 7.0).abs() <= 6.0, |_, _| 0.6);
    stem(frame, 7.0, 11.0, 14.5, 3.0, 0.32);
}

fn shaggy_ink_cap(frame: &mut Frame) {
    stem(frame, 7.0, 10.0, 15.0, 1.6, 0.3);
    let cap = |x: f32, y: f32| (y >= 3.0 && y <= 10.5 && (x - 7.0).abs() <= 3.2) || ell(x, y, 7.0, 3.0, 3.2, 2.4) <= 1.0;
    frame.paint(cap, |x, y| 0.56 - 0.05 * (x - 7.0) + 0.04 * (5.0 - y).max(0.0));
    // the shaggy scales: torn, more toward the rim
    speckle(frame, |x, y| cap(x, y) && y > 2.0, 23, 0.22);
    // the rim turns to ink
    frame.paint(|x, y| (9.6..=10.5).contains(&y) && (x - 7.0).abs() <= 3.2, |_, _| 0.9);
}

fn parasol(frame: &mut Frame) {
    stem(frame, 7.0, 5.0, 14.5, 1.2, 0.3);
    frame.clear(|x, y| (x - 7.0).abs() < 0.7 && y > 5.0 && (y as i32) % 3 == 0);
    frame.paint(|x, y| ell(x, y, 7.0, 8.4, 2.0, 0.6) <= 1.0, |_, _| 0.42);
    frame.paint(|x, y| ell(x, y, 7.0, 14.6, 1.8, 0.8) <= 1.0, |_, _| 0.32);
    gills(frame, (0.5, 13.5), (4.6, 4.9));
    dome(frame, (7.0, 4.6, 6.9, 2.4), 0.5);
    frame.paint(|x, y| ell(x, y, 7.0, 2.4, 1.6, 1.0) <= 1.0, |_, _| 0.72);
    // concentric scales
    frame.clear(|x, y| y <= 4.2 && ell(x, y, 7.0, 4.6, 6.0, 2.2) <= 1.0 && ell(x, y, 7.0, 4.6, 3.6, 1.4) > 1.0 && (x as i32) % 3 == 1);
}

fn puffball(frame: &mut Frame) {
    frame.paint(|x, y| ell(x, y, 7.0, 14.8, 2.2, 0.8) <= 1.0, |_, _| 0.26);
    frame.paint(|x, y| ell(x, y, 7.0, 10.0, 5.4, 4.6) <= 1.0, |x, y| 0.56 + 0.1 * (10.0 - y) / 4.6 - 0.07 * (x - 7.0) / 5.4);
    speckle(frame, |x, y| ell(x, y, 7.0, 10.0, 5.0, 4.2) <= 1.0, 37, 0.12);
    // the pore at the top
    frame.clear(|x, y| ell(x, y, 7.0, 5.9, 0.8, 0.6) <= 1.0);
}

fn oyster(frame: &mut Frame) {
    // the trunk they grow from
    frame.paint(|x, _| x <= 1.0, |_, y| if (y as i32) % 3 == 0 { 0.05 } else { 0.22 });
    for &(cx, cy, rx, ry) in &[(5.2, 4.6, 4.6, 2.6), (7.0, 9.0, 6.0, 2.8), (5.6, 13.4, 4.6, 2.4)] {
        frame.paint(|x, y| x > 1.0 && y > cy && y <= cy + 1.2 && ell(x, y, cx, cy, rx, ry) <= 1.0, |x, _| if (x as i32) % 2 == 0 { 0.36 } else { 0.06 });
        frame.paint(|x, y| x > 1.0 && y <= cy && ell(x, y, cx, cy, rx, ry) <= 1.0, |x, y| 0.54 + 0.1 * (cy - y) / ry - 0.05 * (x - cx) / rx);
    }
}

fn death_cap(frame: &mut Frame) {
    stem(frame, 7.0, 7.0, 13.0, 2.0, 0.28);
    // the drooping skirt, the volva cup
    frame.paint(|x, y| poly(x, y, &[(4.6, 9.0), (9.4, 9.0), (10.0, 10.6), (4.0, 10.6)]), |_, y| 0.45 - 0.1 * (y - 9.0));
    frame.paint(|x, y| poly(x, y, &[(4.2, 12.4), (9.8, 12.4), (9.0, 15.0), (5.0, 15.0)]), |_, _| 0.34);
    frame.clear(|x, y| (5.6..=8.4).contains(&x) && (12.4..13.2).contains(&y));
    gills(frame, (2.0, 12.0), (6.9, 7.1));
    dome(frame, (7.0, 7.0, 5.6, 3.6), 0.48);
}

fn bonnets(frame: &mut Frame) {
    // a cluster of thin bell caps on long stems
    for &(cx, top, size) in &[(3.0, 5.0, 1.6), (6.4, 2.0, 2.0), (9.6, 4.0, 1.8), (12.0, 8.0, 1.4), (5.0, 9.0, 1.3)] {
        frame.paint(|x, y| (x - cx).abs() <= 0.5 && y > top + size && y <= 15.0, |_, _| 0.3);
        frame.paint(|x, y| y <= top + size && ell(x, y, cx, top + size, size, size * 1.4) <= 1.0, |x, _| 0.58 - 0.08 * (x - cx) / size);
    }
}

const SPECIES: [Species; 10] = [
    Species { name: "fly agaric", about: "wide cap with warts, skirt ring, bulb", draw: fly_agaric, spores: (2.0, 12.0, 7.5, 1.0), color: (214, 112, 92) },
    Species { name: "porcini", about: "fat dome, pores, bulbous netted stem", draw: porcini, spores: (2.0, 12.0, 8.6, 1.0), color: (170, 128, 92) },
    Species { name: "morel", about: "tall honeycomb cone, short hollow stem", draw: morel, spores: (4.0, 10.0, 0.5, -1.0), color: (176, 150, 112) },
    Species { name: "chanterelle", about: "wavy funnel, ridges run down the stem", draw: chanterelle, spores: (3.0, 11.0, 8.0, 1.0), color: (222, 168, 80) },
    Species { name: "shaggy ink cap", about: "tall shaggy bell, the rim turns to ink", draw: shaggy_ink_cap, spores: (4.0, 10.0, 11.0, 1.0), color: (208, 202, 192) },
    Species { name: "parasol", about: "flat cap on a tall thin stem, umbo, scales", draw: parasol, spores: (1.0, 13.0, 5.4, 1.0), color: (196, 176, 150) },
    Species { name: "puffball", about: "a ball with a top pore, puffs spores", draw: puffball, spores: (6.0, 8.0, 5.0, -1.0), color: (214, 206, 186) },
    Species { name: "oyster", about: "fans in shelves on a trunk", draw: oyster, spores: (3.0, 11.0, 10.4, 1.0), color: (172, 170, 176) },
    Species { name: "death cap", about: "smooth cap, drooping skirt, volva cup", draw: death_cap, spores: (2.0, 12.0, 7.6, 1.0), color: (170, 178, 140) },
    Species { name: "bonnets", about: "a cluster of thin bells on long stems", draw: bonnets, spores: (2.0, 12.0, 6.0, 1.0), color: (186, 170, 160) },
];

pub fn frame(i: usize, motion: &Motion) -> Frame {
    let species = &SPECIES[i % SPECIES.len()];
    let mut frame = Frame::new();
    (species.draw)(&mut frame);
    // the light sweep: a soft band across the body
    let pos = (motion.t * 2.2).rem_euclid(26.0) - 6.0;
    for (at, tone) in frame.tone.iter_mut().enumerate() {
        if *tone > 0.0 {
            let x = (at % super::DW) as f32;
            *tone += 0.14 * motion.amount * (-((x - pos).powi(2)) / 5.0).exp();
        }
    }
    let count = match motion.status {
        0 => 6,
        1 => 3,
        2 => 1,
        _ => 0,
    };
    let (x0, x1, from, way) = species.spores;
    for k in 0..count {
        let seed = i as u64 * 977 + k as u64 * 131;
        let fall = (motion.t * 2.6 + hash(seed) * 9.0).rem_euclid(9.0);
        let x = x0 + hash(seed + 1) * (x1 - x0) + (fall * 0.8 + hash(seed + 2) * 6.0).sin();
        let y = from + way * fall;
        frame.forced.push((x.round() as i32, y.round() as i32));
    }
    frame
}

fn catalog() -> Vec<Sprite> {
    SPECIES.iter().enumerate().map(|(i, species)| sprite(species.name, species.about, Kind::Mushroom(i), (species.color, species.color), i)).collect()
}

pub fn all() -> &'static [Sprite] {
    static ALL: std::sync::OnceLock<Vec<Sprite>> = std::sync::OnceLock::new();
    ALL.get_or_init(catalog)
}
