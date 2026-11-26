//! Frogs: the mudborne small frog (a compact round body, 2 eye bumps over the head line, the
//! pale throat, tucked legs) in 10 poses. Stippled like GEO A: the back dense, the throat sparse,
//! a cleared line for the mouth. The 2 eyes play like regi eyes; the throat pulses by status.

use super::{Frame, Kind, Motion, Sprite, ell, sprite};
use crate::glyph::Rgb;

type Oval = (f32, f32, f32, f32);

struct Pose {
    name: &'static str,
    about: &'static str,
    body: Oval,
    /// A head apart from the body (profiles).
    head: Option<Oval>,
    /// Eye bump centers (None: hidden behind the head), the bump radius.
    bumps: [Option<(f32, f32)>; 2],
    bump: f32,
    throat: Option<Oval>,
    legs: &'static [Oval],
    /// The mouth: y, from x, to x.
    mouth: Option<(f32, f32, f32)>,
    /// Water line (peeking) or a stone under the frog.
    water: Option<f32>,
    stone: Option<Oval>,
    mirror: bool,
}

const SITTING: Pose = Pose {
    name: "sitting",
    about: "front, sits square",
    body: (7.0, 10.5, 6.2, 4.8),
    head: None,
    bumps: [Some((3.5, 5.0)), Some((10.5, 5.0))],
    bump: 2.3,
    throat: Some((7.0, 12.0, 3.6, 2.8)),
    legs: &[(1.8, 14.6, 2.0, 1.2), (12.2, 14.6, 2.0, 1.2)],
    mouth: Some((7.6, 2.0, 12.0)),
    water: None,
    stone: None,
    mirror: false,
};

const THREE_QUARTER: Pose = Pose {
    name: "3/4 left",
    about: "turned left, the far eye small",
    body: (7.5, 10.6, 5.9, 4.8),
    head: None,
    bumps: [Some((3.2, 5.4)), Some((8.8, 4.6))],
    bump: 2.1,
    throat: Some((5.4, 12.0, 3.0, 2.6)),
    legs: &[(1.8, 14.6, 1.8, 1.1), (11.2, 14.4, 3.0, 1.5)],
    mouth: Some((7.9, 1.6, 9.0)),
    water: None,
    stone: None,
    mirror: false,
};

const PROFILE: Pose = Pose {
    name: "profile left",
    about: "side on, the hind leg folded",
    body: (8.4, 11.2, 5.2, 3.9),
    head: Some((4.2, 9.6, 3.6, 3.0)),
    bumps: [Some((4.2, 6.6)), None],
    bump: 2.0,
    throat: Some((3.8, 11.6, 2.4, 1.6)),
    legs: &[(10.8, 13.2, 2.9, 2.4), (4.4, 14.2, 1.0, 1.6), (12.4, 15.0, 1.6, 0.8)],
    mouth: Some((10.0, 0.6, 5.6)),
    water: None,
    stone: None,
    mirror: false,
};

const POSES: [Pose; 10] = [
    SITTING,
    THREE_QUARTER,
    Pose { name: "3/4 right", about: "turned right, the far eye small", mirror: true, ..THREE_QUARTER },
    PROFILE,
    Pose { name: "profile right", about: "side on, the hind leg folded", mirror: true, ..PROFILE },
    Pose {
        name: "crouched",
        about: "flat to the ground, ready",
        body: (7.0, 12.2, 6.6, 3.4),
        bumps: [Some((3.6, 8.6)), Some((10.4, 8.6))],
        bump: 2.1,
        throat: None,
        legs: &[(1.4, 14.8, 2.0, 1.0), (12.6, 14.8, 2.0, 1.0)],
        mouth: Some((10.6, 2.0, 12.0)),
        ..SITTING
    },
    Pose {
        name: "alert",
        about: "upright, head high",
        body: (7.0, 10.0, 4.9, 5.6),
        bumps: [Some((4.2, 3.8)), Some((9.8, 3.8))],
        bump: 2.0,
        throat: Some((7.0, 11.4, 2.8, 3.4)),
        legs: &[(5.0, 15.0, 1.1, 1.2), (9.0, 15.0, 1.1, 1.2), (2.2, 14.4, 1.4, 1.4), (11.8, 14.4, 1.4, 1.4)],
        mouth: Some((6.6, 3.0, 11.0)),
        ..SITTING
    },
    Pose {
        name: "puffed",
        about: "the throat sac out",
        body: (7.0, 10.0, 6.6, 5.4),
        bumps: [Some((3.2, 4.4)), Some((10.8, 4.4))],
        bump: 2.3,
        throat: Some((7.0, 11.2, 4.6, 3.8)),
        mouth: Some((7.2, 2.0, 12.0)),
        ..SITTING
    },
    Pose {
        name: "peeking",
        about: "eyes over the water line",
        body: (7.0, 10.0, 5.8, 3.4),
        bumps: [Some((4.0, 6.4)), Some((10.0, 6.4))],
        bump: 2.0,
        throat: None,
        legs: &[],
        mouth: None,
        water: Some(9.0),
        ..SITTING
    },
    Pose {
        name: "on a stone",
        about: "small, on a flat stone",
        body: (7.0, 9.0, 5.0, 3.8),
        bumps: [Some((4.0, 4.6)), Some((10.0, 4.6))],
        bump: 1.9,
        throat: Some((7.0, 10.0, 2.8, 2.0)),
        legs: &[(2.8, 12.4, 1.6, 0.9), (11.2, 12.4, 1.6, 0.9)],
        mouth: Some((6.8, 3.0, 11.0)),
        stone: Some((7.0, 15.2, 7.4, 2.4)),
        ..SITTING
    },
];

fn oval(x: f32, y: f32, oval: Oval) -> f32 {
    ell(x, y, oval.0, oval.1, oval.2, oval.3)
}

pub fn frame(i: usize, motion: &Motion) -> Frame {
    let pose = &POSES[i % POSES.len()];
    // the throat: 1 slow breath, a pulse on top while working
    let beat = (motion.t * std::f32::consts::TAU * 0.9).sin().max(0.0).powi(3);
    let swell = 1.0 + 0.18 * motion.amount * beat;
    let mut plain = Frame::new();
    let shade = |y: f32, oval: Oval, base: f32| base + 0.12 * ((oval.1 - y) / oval.3);
    if let Some(stone) = pose.stone {
        plain.paint(|x, y| oval(x, y, stone) <= 1.0, |_, _| 0.12);
    }
    for &leg in pose.legs {
        plain.paint(|x, y| oval(x, y, leg) <= 1.0, |_, _| 0.42);
    }
    plain.paint(|x, y| oval(x, y, pose.body) <= 1.0, |_, y| shade(y, pose.body, 0.5));
    if let Some(head) = pose.head {
        plain.paint(|x, y| oval(x, y, head) <= 1.0, |_, y| shade(y, head, 0.52));
    }
    for (cx, cy) in pose.bumps.iter().flatten() {
        plain.paint(|x, y| ell(x, y, *cx, *cy, pose.bump, pose.bump) <= 1.0, |_, y| 0.58 - 0.03 * (y - cy));
    }
    if let Some((cx, cy, rx, ry)) = pose.throat {
        let throat = (cx, cy, rx * (1.0 + 0.1 * (swell - 1.0)), ry * swell);
        plain.paint(|x, y| oval(x, y, throat) <= 1.0, |_, _| 0.2);
    }
    if let Some((my, from, to)) = pose.mouth {
        plain.clear(|x, y| (y - my).abs() < 0.5 && x >= from && x <= to);
    }
    if let Some(line) = pose.water {
        // under the line: only ripples, the body gone
        let ripple = (motion.t * 1.4).sin() * motion.amount;
        plain.paint(|_, y| y >= line, |x, y| if (y as i32 - line as i32) % 2 == 0 && ((x + ripple * 2.0) as i32 + y as i32) % 3 != 0 { 0.12 } else { 0.0 });
    }
    for (group, bump) in pose.bumps.iter().enumerate() {
        if let Some((cx, cy)) = bump {
            plain.eyes.push((cx.round() as i32, cy.round() as i32, group));
        }
    }
    if pose.mirror {
        mirror(&mut plain);
    }
    plain
}

/// Flips FRAME left to right (eyes swap groups).
fn mirror(frame: &mut Frame) {
    let width = super::DW;
    for row in frame.tone.chunks_mut(width) {
        row.reverse();
    }
    for eye in &mut frame.eyes {
        *eye = (width as i32 - 1 - eye.0, eye.1, 1 - eye.2);
    }
}

const GREEN: Rgb = (122, 168, 128);
const PALE: Rgb = (226, 220, 200);

fn catalog() -> Vec<Sprite> {
    POSES.iter().enumerate().map(|(i, pose)| sprite(pose.name, pose.about, Kind::Frog(i), (GREEN, PALE), i)).collect()
}

pub fn all() -> &'static [Sprite] {
    static ALL: std::sync::OnceLock<Vec<Sprite>> = std::sync::OnceLock::new();
    ALL.get_or_init(catalog)
}
