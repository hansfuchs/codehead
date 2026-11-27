//! Lab only: SDF building blocks for the bio, space and gem bases.

use super::sdf::V;

pub fn len2(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Distance to the segment A-B.
pub fn seg(p: V, a: V, b: V) -> f32 {
    let pa = p - a;
    let ba = b - a;
    let h = (pa.dot(ba) / ba.dot(ba).max(1e-6)).clamp(0.0, 1.0);
    (pa - ba * h).len()
}

/// A ring in the xz plane.
pub fn torus(p: V, big: f32, small: f32) -> f32 {
    len2(len2(p.0, p.2) - big, p.1) - small
}

pub fn rbox(p: V, b: V) -> f32 {
    let q = V(p.0.abs() - b.0, p.1.abs() - b.1, p.2.abs() - b.2);
    len2(len2(q.0.max(0.0), q.1.max(0.0)), q.2.max(0.0)) + q.0.max(q.1).max(q.2).min(0.0)
}

pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// An ellipsoid (approximate distance, fine for marching).
pub fn ellipsoid(p: V, r: V) -> f32 {
    let k0 = V(p.0 / r.0, p.1 / r.1, p.2 / r.2).len();
    let k1 = V(p.0 / (r.0 * r.0), p.1 / (r.1 * r.1), p.2 / (r.2 * r.2)).len();
    k0 * (k0 - 1.0) / k1.max(1e-6)
}

/// A capped cylinder along y.
pub fn cylinder(p: V, r: f32, h: f32) -> f32 {
    let d = (len2(p.0, p.2) - r, p.1.abs() - h);
    len2(d.0.max(0.0), d.1.max(0.0)) + d.0.max(d.1).min(0.0)
}

/// A cone along y: radius R at the base (y = 0), the tip at y = H.
pub fn cone(p: V, r: f32, h: f32) -> f32 {
    let q = len2(p.0, p.2);
    ((q * h + p.1 * r - r * h) / len2(h, r)).max(-p.1)
}

/// Max over |p·n| - r: a convex solid with those face normals.
pub fn planes(p: V, normals: &[V], r: f32) -> f32 {
    normals.iter().map(|n| p.dot(*n).abs()).fold(f32::MIN, f32::max) - r
}

/// N directions spread evenly over the sphere (a Fibonacci lattice).
pub fn sphere_dirs(n: usize) -> Vec<V> {
    let golden = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    (0..n)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / n as f32;
            let r = (1.0 - y * y).sqrt();
            let a = golden * i as f32;
            V(r * a.cos(), y, r * a.sin())
        })
        .collect()
}

/// A ring of N facet normals around y, each tilted TILT up from the horizontal.
pub fn ring(n: usize, tilt: f32, turn: f32) -> Vec<V> {
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32 + turn;
            V(tilt.cos() * a.cos(), tilt.sin(), tilt.cos() * a.sin())
        })
        .collect()
}

/// Distance to the nearest segment of a list.
pub fn segments(p: V, list: &[(V, V)]) -> f32 {
    list.iter().map(|(a, b)| seg(p, *a, *b)).fold(f32::MAX, f32::min)
}

/// A hash in 0..1.
pub fn hash(n: u64) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    (x & 0xFFFF) as f32 / 65535.0
}

/// Distance to the polyline POINTS.
pub fn path(p: V, points: &[V]) -> f32 {
    points.windows(2).map(|pair| seg(p, pair[0], pair[1])).fold(f32::MAX, f32::min)
}
