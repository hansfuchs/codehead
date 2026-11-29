//! CLI exports for the website and tools: hero frames, avatar frames, monolith frames, favicon,
//! 1 frame as ANSI text, the raw shading as PPM.

use std::io::Write;

use crate::glyph::{self, BG, Cell, INK, MODES, Mode, Opts, Rgb, Tint};
use crate::sdf::{self, Shape, View};
use crate::{avatar, mono, regi};


/// The moai from below, 3/4 turned: YAW 0 = the default angle.
pub fn moai_view(yaw: f32, pitch: f32) -> View {
    let mut v = View::new(Shape::Moai);
    v.yaw = 0.22 + yaw;
    v.pitch = -0.22 + pitch;
    v.light = sdf::V(0.35, 0.9, 0.35).norm();
    v
}

/// Frames for the website hero: frames <mode> <cols> <rows> <n> → JSON on stdout. 1 frame per
/// turn step from -0.6 to 0.6 rad; per frame the glyphs and 1 tone digit per cell (0-5 by
/// brightness, 6 an eye, space: blank).
pub fn frames(args: &[String]) {
    let mode = MODES
        .iter()
        .find(|m| Some(m.name()) == args.first().map(|s| s.as_str()))
        .copied()
        .unwrap_or(Mode::Edge);
    let num = |i: usize, d: usize| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (w, h, n) = (num(1, 64), num(2, 34), num(3, 41));
    let mut out = format!("{{\"cols\":{w},\"rows\":{h},\"yaw\":[-0.6,0.6],\"frames\":[");
    for f in 0..n {
        let yaw = -0.6 + 1.2 * f as f32 / (n - 1).max(1) as f32;
        let cells = glyph::render(&moai_view(yaw, 0.0), w, h, Opts::new(mode));
        let lum = |c: Rgb| 0.3 * c.0 as f32 + 0.59 * c.1 as f32 + 0.11 * c.2 as f32;
        let (lo, hi) = (lum((70, 42, 30)), lum(INK));
        let (mut text, mut tone) = (String::new(), String::new());
        for (i, c) in cells.iter().enumerate() {
            if i > 0 && i % w == 0 {
                text.push('\n');
                tone.push('\n');
            }
            text.push(c.ch);
            tone.push(if c.ch == ' ' {
                ' '
            } else if c.fg.0 as i32 - c.fg.1 as i32 > 80 {
                '6'
            } else {
                char::from(
                    b'0' + (((lum(c.fg) - lo) / (hi - lo)).clamp(0.0, 1.0) * 5.0).round() as u8,
                )
            });
        }
        let esc = |s: &str| {
            s.replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
        };
        out += &format!(
            "{}{{\"c\":\"{}\",\"t\":\"{}\"}}",
            if f > 0 { "," } else { "" },
            esc(&text),
            esc(&tone)
        );
    }
    out += "]}";
    println!("{out}");
}

/// The website's crew: avatar-frames <fps> <seconds> <id>... → JSON on stdout. Per avatar id
/// (`geo:40`, `regi:12 eyes=3`): its name, per status FPS*SECONDS frames of 4 rows (7 cells),
/// and 1 spawn (the goo forming the sprite, 13x6 cells, then 0.5 s of the idle avatar).
pub fn avatar_frames(args: &[String]) {
    use avatar::{Avatar, STATUSES, spawn};
    let fps: f32 = args.first().and_then(|s| s.parse().ok()).unwrap_or(12.0);
    let secs: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let n = (fps * secs) as usize;
    let rows_of = |cells: &[avatar::glyph::Cell], w: usize| -> Vec<String> { cells.chunks(w).map(|r| r.iter().map(|c| c.ch).collect()).collect() };
    let mut list = Vec::new();
    for (k, id) in args.iter().skip(2).enumerate() {
        let Some(a) = Avatar::parse(id) else {
            eprintln!("not an avatar id: {id}");
            continue;
        };
        let mut st = serde_json::Map::new();
        for s in STATUSES {
            let fr: Vec<Vec<String>> = (0..n).map(|i| rows_of(&a.cells(s, i as f32 / fps), avatar::W)).collect();
            st.insert(s.name().into(), serde_json::json!(fr));
        }
        let anim = (k * 7 + 3) % spawn::count();
        let snap = spawn::timing(anim).2;
        let target = a.cells(avatar::Status::Idle, snap);
        let live = |t: f32| a.cells(avatar::Status::Idle, snap + t);
        let m = ((snap + 0.15) * fps).ceil() as usize;
        let sp: Vec<Vec<String>> = (0..m).map(|i| rows_of(&spawn::render(anim, &target, &live, i as f32 / fps), spawn::CW)).collect();
        list.push(serde_json::json!({ "id": id, "name": a.name(), "status": st, "spawn": sp, "at": avatar::SPAWN_AT }));
    }
    println!("{}", serde_json::json!({ "fps": fps, "w": avatar::W, "h": avatar::H, "sw": spawn::CW, "sh": spawn::CH, "avatars": list }));
}

/// The website's monolith: monolith-frames <body> <cols> <rows> <n> → JSON on stdout. Braille.
/// Per eye pattern, per turn step (-0.5..0.5 rad): the stone with every eye off (its sockets), as
/// glyphs + 1 tone digit per cell (moai `frames`), and per eye dot the cells it lights (index,
/// glyph). The page plays the talk of the dots live (status, pattern: hotkeys).
pub fn monolith_frames(args: &[String]) {
    use std::sync::atomic::Ordering;
    let num = |i: usize, d: usize| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let (body, w, h, n) = (num(0, 6), num(1, 64), num(2, 34), num(3, 21));
    let lum = |c: Rgb| 0.3 * c.0 as f32 + 0.59 * c.1 as f32 + 0.11 * c.2 as f32;
    let (lo, hi) = (lum((70, 42, 30)), lum(INK));
    let tone = |c: &Cell| -> char {
        if c.ch == ' ' || c.ch == '\u{2800}' {
            ' '
        } else if c.fg.0 as i32 - c.fg.1 as i32 > 80 {
            '6'
        } else {
            char::from(b'0' + (((lum(c.fg) - lo) / (hi - lo)).clamp(0.0, 1.0) * 5.0).round() as u8)
        }
    };
    let esc = |s: &str| {
        s.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
    };
    let mut out = format!(
        "{{\"cols\":{w},\"rows\":{h},\"yaw\":[-0.5,0.5],\"body\":\"{}\",\"patterns\":[",
        mono::BODIES[body].name()
    );
    for (pi, pat) in regi::PATTERNS.iter().enumerate() {
        let m = &mono::all()[body * regi::PATTERNS.len() + pi];
        let dots: Vec<String> = pat
            .dots()
            .iter()
            .map(|(x, y)| format!("[{x},{y}]"))
            .collect();
        out += &format!(
            "{}{{\"name\":\"{}\",\"talk\":\"{}\",\"dots\":[{}],\"frames\":[",
            if pi > 0 { "," } else { "" },
            pat.name(),
            m.talk.name(),
            dots.join(",")
        );
        for f in 0..n {
            let mut v = View::new(Shape::Mono((body * regi::PATTERNS.len() + pi) as u16));
            v.yaw = 0.35 - 0.5 + f as f32 / (n - 1).max(1) as f32;
            v.pitch = -0.2;
            v.light = sdf::V(0.35, 0.9, 0.35).norm();
            v.rim = 0.04;
            let o = Opts::new(Mode::Braille);
            mono::FORCE.store(2, Ordering::Relaxed);
            let off = glyph::render(&v, w, h, o);
            mono::FORCE.store(1, Ordering::Relaxed);
            let on = glyph::render(&v, w, h, o);
            mono::FORCE.store(0, Ordering::Relaxed);
            // each changed cell to its nearest eye dot
            let centers: Vec<(f32, f32)> = m
                .eyes()
                .into_iter()
                .map(|c| {
                    let (u, vv) = v.project(c);
                    (u * h as f32 + w as f32 / 2.0, (1.0 - vv) * h as f32 / 2.0)
                })
                .collect();
            let mut eyes: Vec<Vec<String>> = vec![Vec::new(); centers.len()];
            for (i, (a, b)) in off.iter().zip(&on).enumerate() {
                if a.ch == b.ch && a.fg == b.fg {
                    continue;
                }
                let (cx, cy) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let k = (0..centers.len()).min_by(|&p, &q| {
                    let d = |c: (f32, f32)| (c.0 - cx).powi(2) + (c.1 - cy).powi(2) * 4.0;
                    d(centers[p]).total_cmp(&d(centers[q]))
                });
                if let Some(k) = k {
                    eyes[k].push(format!("[{i},\"{}\"]", esc(&b.ch.to_string())));
                }
            }
            let (mut text, mut tones) = (String::new(), String::new());
            for (i, c) in off.iter().enumerate() {
                if i > 0 && i % w == 0 {
                    text.push('\n');
                    tones.push('\n');
                }
                text.push(c.ch);
                tones.push(tone(c));
            }
            let eyes: Vec<String> = eyes.iter().map(|e| format!("[{}]", e.join(","))).collect();
            out += &format!(
                "{}{{\"c\":\"{}\",\"t\":\"{}\",\"e\":[{}]}}",
                if f > 0 { "," } else { "" },
                esc(&text),
                esc(&tones),
                eyes.join(",")
            );
        }
        out += "]}";
    }
    out += "]}";
    println!("{out}");
}

/// The favicon: the moai in braille, seen from below in profile, as an SVG of dots on the
/// paper color. favicon <rows> <yaw> <pitch> <zoom> <focus>: rows of cells, 2x as many columns,
/// so the dot grid is square.
pub fn favicon(args: &[String]) {
    let num = |i: usize, d: f32| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let h = num(0, 8.0) as usize;
    let w = h * 2;
    let mut v = View::new(Shape::Moai);
    v.yaw = num(1, 1.05);
    v.pitch = num(2, -0.25);
    v.zoom = num(3, 1.3);
    v.focus = num(4, 0.3);
    v.light = sdf::V(0.6, 0.6, 0.5).norm();
    let cells = glyph::render(&v, w, h, Opts::new(Mode::Braille));
    const BIT: [[u32; 2]; 4] = [[0x01, 0x08], [0x02, 0x10], [0x04, 0x20], [0x40, 0x80]];
    let n = w * 2;
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\"><rect width=\"{n}\" height=\"{n}\" fill=\"#150700\"/>"
    );
    for (i, c) in cells.iter().enumerate() {
        let bits = (c.ch as u32).wrapping_sub(0x2800);
        if bits > 0xFF {
            continue;
        }
        let fill = format!("#{:02x}{:02x}{:02x}", c.fg.0, c.fg.1, c.fg.2);
        for dy in 0..4 {
            for dx in 0..2 {
                if bits & BIT[dy][dx] != 0 {
                    let (x, y) = ((i % w) * 2 + dx, (i / w) * 4 + dy);
                    out += &format!(
                        "<circle cx=\"{}.5\" cy=\"{}.5\" r=\".42\" fill=\"{fill}\"/>",
                        x, y
                    );
                }
            }
        }
    }
    out += "</svg>";
    println!("{out}");
}

pub fn print_frame(args: &[String]) {
    let mode = MODES
        .iter()
        .find(|m| Some(m.name()) == args.first().map(|s| s.as_str()))
        .copied()
        .unwrap_or(Mode::Shape);
    let w: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(72);
    let h: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(34);
    let v = moai_view(args.get(3).and_then(|s| s.parse().ok()).unwrap_or(0.0), 0.0);
    let mut o = Opts::new(mode);
    let env = |k: &str, d: f32| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(d)
    };
    o.ink = (
        env("INK0", o.ink.0),
        env("INK1", o.ink.1),
        env("FLOOR", o.ink.2),
    );
    o.contrast = env("K", o.contrast);
    o.crease = env("CREASE", o.crease);
    let cells = glyph::render(&v, w, h, o);
    let mut out = std::io::stdout().lock();
    for row in cells.chunks(w) {
        for c in row {
            let _ = match c.bg {
                Some(b) => write!(
                    out,
                    "\x1b[38;2;{};{};{}m\x1b[48;2;{};{};{}m{}",
                    c.fg.0, c.fg.1, c.fg.2, b.0, b.1, b.2, c.ch
                ),
                None => write!(
                    out,
                    "\x1b[38;2;{};{};{}m\x1b[49m{}",
                    c.fg.0, c.fg.1, c.fg.2, c.ch
                ),
            };
        }
        let _ = writeln!(out, "\x1b[0m");
    }
}

/// The raw shading as a P6 image: ppm <size> <yaw>.
pub fn ppm(args: &[String]) {
    let n: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(320);
    let v = moai_view(args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.0), 0.0);
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "P6 {n} {n} 255");
    for y in 0..n {
        for x in 0..n {
            let p = v.sample(2.0 * x as f32 / n as f32 - 1.0, 1.0 - 2.0 * y as f32 / n as f32);
            let c = if p.hit { glyph::color(Tint::Ink, &p) } else { BG };
            let _ = out.write_all(&[c.0, c.1, c.2]);
        }
    }
}
