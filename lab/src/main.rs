//! codehead lab: ASCII experiments for the mascot, agent avatars and loaders. Its own crate
//! (lab/Cargo.toml): 0 CI, 0 git hook, 0 tidy.
//!
//! ```sh
//! just lab                                            # the TUI
//! just lab page avatars/bio/solid 1.2 160 48          # 1 page as plain text (page t w h [pick] [status 1-5])
//! just lab print shape 72 34                          # 1 moai frame as ANSI text (mode w h [yaw])
//! ```
//!
//! Tabs: avatars (regi › catalog, float · geo, bio, space › solid, outline) · experiments (loaders,
//! monolith, big, tokens, colors) · app (screens, thread, settings, menus, dropdowns, modals).
//! app: codehead's own screens on a mock world (stage.rs), compiled from codehead's files: 0 copies.
//! Needs a built codehead for the hosts (`cargo build --release`, else `codehead` on PATH).
//! ↓ / enter / click: into the screen, its keys are codehead's; esc esc: back to the tab bars.
//! `just lab app/menus/quick`: the TUI at a page · `just lab scene app/menus/quick 150 40 3`: 1
//! scene as text (w h seconds; `start:f2 e`, `done:f2`, `crew:ctrl+p`: an own key script).
//! Checks: fit (zoom shares), fit check, jumps (animation seams), blocked (the warn yellow);
//! family-sheet, regi-sheet (frames as text); export-live (the families for codehead).
//! Keys: ↑↓ row (tab bars, filters, page) · ←→ change the row · tab next page · s status · p spawn ·
//! e eyes · f float speed · space pause · esc tabs · q quit

#![allow(dead_code, unused_imports, clippy::all)]
// codehead's own tests compile here too (cfg(test)): their json! depth
#![recursion_limit = "256"]

mod app;
mod big;
mod colors;
mod export;
mod fx;
mod gallery;
mod nav;
mod pages;
mod solid2;
mod stage;
mod tokens;
#[cfg(test)]
mod app_tests;
// codehead's avatar module as of the lab's build (its files: lab/src/avatar)
#[path = "avatar/mod.rs"]
mod avatar;

// codehead itself, compiled from its own files: the screens tab shows the app's screens and
// components as they are, 0 copies. `crate::…` paths of codehead resolve here.
#[path = "../../src/domain/mod.rs"]
mod domain;
#[path = "../../src/engine/mod.rs"]
mod engine;
#[path = "../../src/features/mod.rs"]
mod features;
#[path = "../../src/infra/mod.rs"]
mod infra;
#[path = "../../src/screens/mod.rs"]
mod screens;
#[path = "../../src/ui/mod.rs"]
mod ui;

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
        Some("family-sheet") => return Ok(print_family(rest)),
        Some("fit") => return Ok(print_fit(rest)),
        Some("jumps") => return Ok(print_jumps()),
        Some("blocked") => return Ok(print_blocked()),
        Some("export-live") => return Ok(print_export()),
        Some("regi-sheet") => return Ok(print_regi(rest)),
        Some("scene") => return Ok(print_scene(rest)),
        _ => {}
    }
    let mut app = app::App::new();

    // `lab app/screens/threads`: the TUI at that page (`lab app`: its 1st page); any other word:
    // codehead's own command (the hosts and scripted agents of the mock world start this binary)
    if let Some(page) = args.first() {
        let first = nav::Nav::pages().into_iter().find(|path| path == page || path.starts_with(&format!("{page}/")));
        let Some(path) = first else { return Err(codehead(&args)) };

        app.nav.open(&path);
    }

    let res = tui(&mut app);

    if let Err(error) = &res {
        eprintln!("lab: {error}");
    }
    Ok(())
}

/// The real codehead with ARGS in place of this process: the build of this repo, else the one
/// on $PATH.
fn codehead(args: &[String]) -> std::io::Error {
    use std::os::unix::process::CommandExt;

    let built = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/release/codehead"));
    let bin = if built.exists() { built } else { std::path::Path::new("codehead") };

    std::process::Command::new(bin).args(args).exec()
}

type LiveStage = stage::Stage<ratatui::backend::CrosstermBackend<ui::frames::Frames>>;
type Screen = ratatui::Terminal<ratatui::backend::CrosstermBackend<ui::frames::Frames>>;

/// The terminal of a scene: codehead's screen draws in AREA only.
fn scene_terminal(area: Rect) -> Screen {
    let options = ratatui::TerminalOptions { viewport: ratatui::Viewport::Fixed(area) };

    ratatui::Terminal::with_options(ui::frames::backend(), options).expect("terminal")
}

fn tui(app: &mut app::App) -> std::io::Result<()> {
    let mut out = std::io::stdout();
    let mut tty = ui::terminal::Tty { enhanced: false };

    infra::terminal::restore_on_panic();
    tty.enter(&mut out)?;
    let mut term = ratatui::Terminal::new(ui::frames::backend())?;
    let mut stage: Option<LiveStage> = None;
    let res = frames(app, &mut term, &mut stage);

    if let Some(stage) = &stage {
        stage.close();
    }

    tty.leave(&mut out);
    res
}

fn frames(app: &mut app::App, term: &mut Screen, stage: &mut Option<LiveStage>) -> std::io::Result<()> {
    let mut last = Instant::now();
    let mut leaf = String::new();

    loop {
        let now = Instant::now();
        if !app.paused {
            app.t += (now - last).as_secs_f32();
            app.frame += 1;
        }
        last = now;

        // a new page: the cells of the page before are not the terminal's any more (a scene
        // draws with its own terminal)
        if leaf != app.nav.leaf() {
            leaf = app.nav.leaf();
            term.clear()?;
        }

        let mut full = Rect::default();
        term.draw(|frame| {
            full = frame.area();
            app.draw(frame.buffer_mut(), full);
        })?;
        let area = app.stage_area(full);

        if app.on_stage() {
            scene_frame(app, stage, &leaf, area);
        }

        if !event::poll(Duration::from_millis(33))? {
            continue;
        }

        while event::poll(Duration::ZERO)? {
            let event = event::read()?;
            let on_page = app.on_stage() && app.focus == app.stage_row();

            match (event, stage.as_mut()) {
                (event, Some(stage)) if on_page => stage.event(event),
                (Event::Key(key), _) if key.kind == KeyEventKind::Press => {
                    if app.key(key.code) {
                        return Ok(());
                    }
                }
                // a click into the scene: the keys go to it, the click too
                (Event::Mouse(mouse), Some(stage)) if app.on_stage() && area.contains((mouse.column, mouse.row).into()) => {
                    if matches!(mouse.kind, event::MouseEventKind::Down(_)) {
                        app.focus = app.stage_row();
                    }
                    stage.event(Event::Mouse(mouse));
                }
                _ => {}
            }
        }
    }
}

/// 1 frame of the scene of page LEAF in AREA; the mock world starts with the 1st scene.
fn scene_frame(app: &mut app::App, stage: &mut Option<LiveStage>, leaf: &str, area: Rect) {
    if stage.is_none() && app.note.is_empty() {
        match stage::Stage::new(scene_terminal) {
            Ok(new) => *stage = Some(new),
            Err(error) => app.note = format!("0 mock world: {error}"),
        }
    }

    let Some(stage) = stage else { return };

    stage.show(leaf, area);

    match stage.tick(app.focus == app.stage_row()) {
        stage::Turn::Stay => {}
        stage::Turn::Leave => app.focus = app.stage_row().saturating_sub(1),
        stage::Turn::Home(home) => {
            stage.go_home(home);
            app.nav.open("app/screens/new");
        }
    }
}

/// 1 scene as plain text, 0 lab rows: scene <path> [w h] [seconds] (a thread scene needs a
/// terminal: `script -qc "lab scene …" /dev/null`).
fn print_scene(args: &[String]) {
    let num = |i: usize, d: f32| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(d);
    let path = args.first().map(String::as_str).unwrap_or("app/screens/new");
    let area = Rect::new(0, 0, num(1, 160.0) as u16, num(2, 44.0) as u16);

    let mut stage = match stage::Stage::new(|area| ratatui::Terminal::new(ratatui::backend::TestBackend::new(area.width, area.height)).expect("terminal")) {
        Ok(stage) => stage,
        Err(error) => return eprintln!("0 mock world: {error}"),
    };

    stage.show(path, area);
    let until = Instant::now() + Duration::from_secs_f32(num(3, 2.5));

    while Instant::now() < until {
        stage.tick(false);
        std::thread::sleep(Duration::from_millis(30));
    }

    println!("{}", stage.dump());
    stage.close();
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
    let look = Look { eyes: None, speed: 1.0 };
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

/// jumps: per family entry and moving status, the seams of its animation over 12 s. Each frame
/// step (1/30 s) that changes dots is halved 7 times toward its larger change: smooth motion
/// shrinks to a few dots in 0.26 ms (a dither level flips on a flat face), a seam (a loop that
/// restarts, a value that jumps) stays ≥ 10.
fn print_jumps() {
    use avatar::geo::Family;
    use gallery::{Look, Render, Source};
    let look = Look { eyes: None, speed: 1.0 };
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
    let look = Look { eyes: None, speed: 1.0 };
    let warn = |c: glyph::Rgb| c.0 as i32 > c.2 as i32 + 30 && c.1 as i32 > c.2 as i32 + 15 && c.0 >= c.1 && (c.1 as f32 / c.0.max(1) as f32 - 170.0 / 224.0).abs() < 0.12;
    let mut sources = vec![("regi", Source::Cat(avatar::Cat::Regi))];
    for (name, group) in [("geo", Family::Geo), ("bio", Family::Bio), ("space", Family::Space)] {
        sources.push((name, Source::Family(group, Render::Solid2)));
        sources.push((name, Source::Family(group, Render::Outline)));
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

/// export-live: the 3 families as data for codehead (src/domain/avatar/families.rs): per entry
/// the base, the motion, the speed, the phase and the zoom share, in gallery order.
fn print_export() {
    use avatar::geo::Family;
    for group in [Family::Geo, Family::Bio, Family::Space] {
        println!("== {group:?}");
        for shape in avatar::family(group) {
            match shape {
                avatar::sdf::Shape::Geo(i) => {
                    let entry = &avatar::geo::all()[*i as usize];
                    println!("G|{:?}|{:?}|{:.4}|{:.4}|{:.3}", entry.base, entry.motion, entry.speed, entry.phase, avatar::fit::geo(*i as usize));
                }
                other => {
                    let k = avatar::sdf::AVATARS.iter().position(|solid| solid == other).unwrap_or(0);
                    println!("S|{other:?}|{:.3}", avatar::fit::solid(k));
                }
            }
        }
    }
}
