//! codehead lab: ASCII experiments for the mascot, agent avatars and loaders. Its own crate
//! (lab/Cargo.toml): 0 CI, 0 git hook, 0 tidy.
//!
//! ```sh
//! just lab                                            # the TUI
//! just lab page avatars/experiments/frogs 1.2 160 48   # 1 page as plain text (page t w h [pick] [status 1-5])
//! just lab print shape 72 34                          # 1 moai frame as ANSI text (mode w h [yaw])
//! ```
//!
//! Tabs: avatars (regi › catalog, float · geo, bio, space › solid, outline · experiments › monolith, frogs,
//! mushrooms) · experiments (loaders, monolith, big, tokens).
//! Keys: ↑↓ row (tab bars, filters, page) · ←→ change the row · tab next page · s status · p spawn ·
//! e eyes · f float speed · c colors · space pause · esc tabs · q quit

mod app;
mod big;
mod export;
mod fx;
mod gallery;
mod nav;
mod pages;
mod solid2;
mod species;
mod tokens;
#[cfg(test)]
mod app_tests;
// codehead's avatar module as of the lab's build (its files: lab/src/avatar)
#[path = "avatar/mod.rs"]
mod avatar;

use std::time::{Duration, Instant};

use avatar::{glyph, mono, regi, sdf, spawn};
use glyph::{BG, Cell, Rgb};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::layout::Rect;
use ratatui::style::Color;

fn rgb(c: Rgb) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

fn put(buf: &mut Buffer, x: u16, y: u16, c: Cell) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        cell.set_char(c.ch);
        cell.set_fg(rgb(c.fg));
        cell.set_bg(rgb(c.bg.unwrap_or(BG)));
    }
}

fn blit(buf: &mut Buffer, x: u16, y: u16, w: usize, cells: &[Cell]) {
    for (i, c) in cells.iter().enumerate() {
        put(buf, x + (i % w) as u16, y + (i / w) as u16, *c);
    }
}

fn write(buf: &mut Buffer, x: u16, y: u16, s: &str, fg: Rgb) {
    for (i, ch) in s.chars().enumerate() {
        put(buf, x + i as u16, y, Cell { ch, fg, bg: None });
    }
}

/// 1 page as plain text: page <path> <t> [w h] [pick] [status 1-5].
fn print_page(args: &[String]) {
    let num = |i: usize, d: f32| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let mut app = app::App::new();
    let path = args.first().map(String::as_str).unwrap_or("avatars/regi/catalog");
    if !app.nav.open(path) {
        eprintln!("not a page: {path}; pages: {}", nav::Nav::pages().join(", "));
        return;
    }
    app.t = num(1, 0.0);
    let (w, h) = (num(2, 160.0) as u16, num(3, 48.0) as u16);
    app.picks.insert(app.nav.leaf(), num(4, 0.0) as usize);
    app.status = (num(5, 0.0) as usize).checked_sub(1);
    app.focus = 99;
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    app.draw(&mut buf, area);
    for y in 0..h {
        let row: String = (0..w).map(|x| buf[(x, y)].symbol().to_string()).collect();
        println!("{}", row.trim_end());
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let rest = args.get(1..).unwrap_or(&[]);
    match args.first().map(String::as_str) {
        Some("favicon") => return Ok(export::favicon(rest)),
        Some("monolith-frames") => return Ok(export::monolith_frames(rest)),
        Some("avatar-frames") => return Ok(export::avatar_frames(rest)),
        Some("frames") => return Ok(export::frames(rest)),
        Some("ppm") => return Ok(export::ppm(rest)),
        Some("print") => return Ok(export::print_frame(rest)),
        Some("page") => return Ok(print_page(rest)),
        Some("sprites") => return Ok(print_sprites(rest)),
        Some("geo-sheet") => return Ok(print_geo(rest)),
        Some("family-sheet") => return Ok(print_family(rest)),
        Some("fit") => return Ok(print_fit(rest)),
        Some("edges") => return Ok(print_edges()),
        Some("jumps") => return Ok(print_jumps()),
        Some("blocked") => return Ok(print_blocked()),
        Some("regi-sheet") => return Ok(print_regi(rest)),
        _ => {}
    }
    let mut app = app::App::new();
    let mut term = ratatui::init();
    let mut last = Instant::now();
    let res = loop {
        let now = Instant::now();
        if !app.paused {
            app.t += (now - last).as_secs_f32();
            app.frame += 1;
        }
        last = now;
        if let Err(e) = term.draw(|frame| {
            let area = frame.area();
            app.draw(frame.buffer_mut(), area);
        }) {
            break Err(e);
        }
        if event::poll(Duration::from_millis(33))?
            && let Event::Key(key) = event::read()?
            && key.kind == KeyEventKind::Press
            && app.key(key.code)
        {
            break Ok(());
        }
    };
    ratatui::restore();
    res
}

/// Every sprite of a species category, working at 0, 0.6, 1.2 s: sprites <monolith|frogs|mushrooms>.
fn print_sprites(args: &[String]) {
    let cat = match args.first().map(String::as_str) {
        Some("monolith") => species::Category::Monolith,
        Some("mushrooms") => species::Category::Mushrooms,
        _ => species::Category::Frogs,
    };
    for sp in cat.all() {
        println!("{} · {}", sp.name, sp.about);
        let frames = species::preview(sp);
        for row in 0..4 {
            let line: Vec<String> = frames.iter().map(|cells| cells[row * 7..row * 7 + 7].iter().map(|c| c.ch).collect()).collect();
            println!("  {}", line.join("   "));
        }
    }
}

/// Geo avatars as frames, solid then solid 2, 1 line each: geo-sheet <status 0-4> <index>...
fn print_geo(args: &[String]) {
    let status: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(0);
    for id in args.iter().skip(1).filter_map(|s| s.parse::<usize>().ok()) {
        let old = |t: f32| avatar::Avatar { cat: avatar::Cat::Geo, idx: id, eyes: None, speed: 1.0 }.cells(avatar::STATUSES[status], t);
        let new = |t: f32| solid2::cells(id, status, t, 1.0);
        println!("{:03} {}", id + 1, avatar::geo_at(id).1);
        for render in [&old as &dyn Fn(f32) -> Vec<Cell>, &new] {
            let frames: Vec<Vec<Cell>> = (0..8).map(|k| render(k as f32 * 0.35)).collect();
            for row in 0..4 {
                let line: Vec<String> = frames.iter().map(|cells| cells[row * 7..row * 7 + 7].iter().map(|c| c.ch).collect()).collect();
                println!("{}", line.join("  "));
            }
        }
    }
}

/// A family as frames (working, 4 per entry), 1 line per entry: family-sheet <geo|bio|space>
/// <solid|outline> [from] [to].
fn print_family(args: &[String]) {
    use avatar::geo::Family;
    use gallery::{Look, Render, Source};
    let group = match args.first().map(String::as_str) {
        Some("bio") => Family::Bio,
        Some("space") => Family::Space,
        _ => Family::Geo,
    };
    let render = match args.get(1).map(String::as_str) {
        Some("outline") => Render::Outline,
        _ => Render::Solid2,
    };
    let source = Source::Family(group, render);
    let from: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let to: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(source.count());
    let look = Look { eyes: None, speed: 1.0, palette: 1 };
    for i in from..to.min(source.count()) {
        println!("{:03} {}", i + 1, source.name(i, look));
        let frames: Vec<Vec<Cell>> = (0..4).map(|k| source.cells(i, 0, k as f32 * 0.5, look)).collect();
        for row in 0..4 {
            let line: Vec<String> = frames.iter().map(|cells| cells[row * 7..row * 7 + 7].iter().map(|c| c.ch).collect()).collect();
            println!("{}", line.join("  "));
        }
    }
}

/// The largest extent of SHAPE (gallery phase I) over its animation, as a share of the avatar box
/// (1: it touches the edge; > 1: cut off). Rays on a grid around the box edge, the working pose
/// at 30 times over 12 s, plus the blocked shake.
fn extent(shape: avatar::sdf::Shape, i: usize, offset: f32) -> f32 {
    let (half_u, half_v) = (0.875f32, 1.0f32);
    let mut worst = 0.0f32;
    for step in 0..48 {
        let t = offset + step as f32 * 0.27;
        let status = match step % 12 {
            7 => avatar::Status::Blocked,
            11 => avatar::Status::Done,
            _ => avatar::Status::Working,
        };
        let (view, _) = avatar::geo_view(shape, status, t, i as f32 * 1.7, 0);
        // the star points of a galaxy count too
        if let avatar::sdf::Shape::Geo(index) = shape {
            for point in avatar::geo::all()[index as usize].trail(view.t) {
                let (u, v) = view.project(point);
                worst = worst.max((u.abs() / half_u).max(v.abs() / half_v));
            }
        }
        let mut u = -1.5f32;
        while u <= 1.5 {
            let mut v = -1.7f32;
            while v <= 1.7 {
                let share = (u.abs() / half_u).max(v.abs() / half_v);
                if share > 0.8 && share > worst && view.sample(u, v).hit {
                    worst = share;
                }
                v += 0.05;
            }
            u += 0.05;
        }
    }
    worst
}

/// fit [check]: per geo catalog entry the zoom share that keeps it inside the box over its whole
/// animation → src/avatar/fit_table.rs. check: the entries still cut off with the table.
fn print_fit(args: &[String]) {
    let check = args.first().map(String::as_str) == Some("check");
    let at: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(0.33);
    let n = avatar::geo::all().len();
    let threads = std::thread::available_parallelism().map(|k| k.get()).unwrap_or(4);
    let results: Vec<(usize, f32)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|k| scope.spawn(move || (k..n).step_by(threads).map(|i| (i, if check { extent(avatar::sdf::Shape::Geo(i as u16), i, at) } else { [0.0, 0.13, 0.27].iter().map(|offset| extent(avatar::sdf::Shape::Geo(i as u16), i, *offset)).fold(0.0, f32::max) })).collect::<Vec<_>>()))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut shares = vec![1.0f32; n];
    for (i, e) in results {
        shares[i] = e;
    }
    if check {
        let cut: Vec<String> = shares.iter().enumerate().filter(|(_, e)| **e > 1.0).map(|(i, e)| format!("{i} {} {e:.2}", avatar::geo::all()[i].name)).collect();
        println!("{} of {n} cut off", cut.len());
        for line in cut {
            println!("  {line}");
        }
        for (k, shape) in avatar::sdf::AVATARS.iter().enumerate() {
            println!("solid {k} {}: {:.2}", shape.name(), extent(*shape, k, at));
        }
        return;
    }
    // the table already in use scales the measure: the new share builds on it (runs converge);
    // 0.92: air for the moments between the samples
    let next = |old: f32, e: f32| (old * 0.92 / e.max(0.01)).min(1.0);
    let geo: Vec<String> = shares.iter().enumerate().map(|(i, e)| format!("{:.3}", next(avatar::fit::geo(i), *e))).collect();
    let solids: Vec<String> = avatar::sdf::AVATARS.iter().enumerate().map(|(k, shape)| format!("{:.3}", next(avatar::fit::solid(k), [0.0, 0.13, 0.27].iter().map(|offset| extent(*shape, k, *offset)).fold(0.0, f32::max)))).collect();
    let body = format!(
        "//! Generated by `just lab fit`: per shape the zoom share that keeps it inside the 7x4 box over\n//! its whole animation. Edit a shape, then run it again (twice: it converges).\n\npub const GEO: [f32; {n}] = [{}];\n\npub const SOLIDS: [f32; {}] = [{}];\n",
        geo.join(", "),
        solids.len(),
        solids.join(", ")
    );
    std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/avatar/fit_table.rs"), body).expect("write fit_table.rs");
    println!("{} of {n} measured over 0.92 of the box (zoom changed)", shares.iter().filter(|e| **e > 0.92).count());
}

/// edges: the experiment sprites that light a dot on a side or the top edge of the box (likely
/// cut off) at any time; the bottom edge is the floor they rest on.
fn print_edges() {
    use species::Category;
    for cat in [Category::Monolith, Category::Frogs, Category::Mushrooms] {
        for sp in cat.all() {
            let mut hits = 0;
            for s in 0..5 {
                for k in 0..80 {
                    let (lit, tone) = species::dots(sp, s, k as f32 * 0.1, None);
                    let edge = |x: usize, y: usize| x == 0 || y == 0 || x == species::DW - 1;
                    hits += (0..lit.len()).filter(|at| lit[*at] == 1 && tone[*at] > 0.0 && edge(at % species::DW, at / species::DW)).count();
                }
            }
            if hits > 0 {
                println!("{:?} {}: {hits} edge dots", cat, sp.name);
            }
        }
    }
}

/// jumps: per family entry and moving status, the seams of its animation over 12 s. Each frame
/// step (1/30 s) that changes dots is halved 7 times toward its larger change: smooth motion
/// shrinks to a few dots in 0.26 ms (a dither level flips on a flat face), a seam (a loop that
/// restarts, a value that jumps) stays ≥ 10.
fn print_jumps() {
    use avatar::geo::Family;
    use gallery::{Look, Render, Source};
    let look = Look { eyes: None, speed: 1.0, palette: 1 };
    let bits = |cells: &[Cell]| -> Vec<u32> { cells.iter().map(|c| if ('\u{2800}'..='\u{28FF}').contains(&c.ch) { c.ch as u32 - 0x2800 } else { 0 }).collect() };
    let diff = |a: &[u32], b: &[u32]| a.iter().zip(b).map(|(x, y)| (x ^ y).count_ones()).sum::<u32>();
    for group in [Family::Geo, Family::Bio, Family::Space] {
        let source = Source::Family(group, Render::Solid2);
        let found: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = (0..16)
                .map(|k| {
                    scope.spawn(move || {
                        let mut out = Vec::new();
                        for i in (k..source.count()).step_by(16) {
                            for s in 0..3 {
                                let frame = |t: f32| bits(&source.cells(i, s, t, look));
                                for step in 0..360 {
                                    let (mut from, mut to) = (step as f32 / 30.0, (step + 1) as f32 / 30.0);
                                    let (mut a, mut b) = (frame(from), frame(to));
                                    if diff(&a, &b) < 6 {
                                        continue;
                                    }
                                    for _ in 0..7 {
                                        let mid = (from + to) / 2.0;
                                        let m = frame(mid);
                                        if diff(&a, &m) >= diff(&m, &b) { (to, b) = (mid, m) } else { (from, a) = (mid, m) }
                                    }
                                    let left = diff(&a, &b);
                                    if left >= 10 {
                                        out.push(format!("{group:?} {:03} {} · status {s}: seam at {from:.4} s ({left} dots in 0.26 ms)", i + 1, source.name(i, look)));
                                        break;
                                    }
                                }
                            }
                        }
                        out
                    })
                })
                .collect();
            handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        });
        for line in &found {
            println!("{line}");
        }
        println!("{group:?}: {} seams", found.len());
    }
}

/// regi-sheet [status]: every regi avatar, 4 frames each (0, 0.5, 1, 1.5 s).
fn print_regi(args: &[String]) {
    let status: usize = args.first().and_then(|s| s.parse().ok()).unwrap_or(2);
    let look = regi::Look::default();
    for (i, avatar) in regi::all().iter().enumerate() {
        println!("{:03} {}", i + 1, avatar.name(&look));
        let frames: Vec<Vec<Cell>> = (0..4).map(|k| regi::render(avatar, status, k as f32 * 0.5, &look)).collect();
        for row in 0..4 {
            let line: Vec<String> = frames.iter().map(|cells| cells[row * 7..row * 7 + 7].iter().map(|c| c.ch).collect()).collect();
            println!("{}", line.join("  "));
        }
    }
}

/// blocked: every gallery's avatars in the blocked status: the cells that are not the warn
/// yellow (each drawn cell: a mix of the background and WARN).
fn print_blocked() {
    use avatar::geo::Family;
    use gallery::{Look, Render, Source};
    let look = Look { eyes: None, speed: 1.0, palette: 1 };
    let warn = |c: glyph::Rgb| c.0 as i32 > c.2 as i32 + 30 && c.1 as i32 > c.2 as i32 + 15 && c.0 >= c.1 && (c.1 as f32 / c.0.max(1) as f32 - 170.0 / 224.0).abs() < 0.12;
    let mut sources = vec![("regi", Source::Cat(avatar::Cat::Regi))];
    for (name, group) in [("geo", Family::Geo), ("bio", Family::Bio), ("space", Family::Space)] {
        sources.push((name, Source::Family(group, Render::Solid2)));
        sources.push((name, Source::Family(group, Render::Outline)));
    }
    for (name, cat) in [("monolith", species::Category::Monolith), ("frogs", species::Category::Frogs), ("mushrooms", species::Category::Mushrooms)] {
        sources.push((name, Source::Species(cat)));
    }
    for (name, source) in sources {
        let mut bad = Vec::new();
        for i in 0..source.count() {
            for k in 0..6 {
                let cells = source.cells(i, 3, k as f32 * 0.7, look);
                if let Some(cell) = cells.iter().find(|c| c.ch != ' ' && c.ch != '\u{2800}' && !warn(c.fg)) {
                    if std::env::var("BLOCKED_DEBUG").is_ok() {
                        eprintln!("{name} {:03}: {:?} {}", i + 1, cell.fg, cell.ch);
                    }
                    bad.push(i + 1);
                    break;
                }
            }
        }
        println!("{name}: {} of {} not all yellow {:?}", bad.len(), source.count(), &bad[..bad.len().min(12)]);
    }
}
