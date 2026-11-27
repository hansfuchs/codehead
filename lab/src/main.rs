//! codehead lab: ASCII experiments for the mascot, agent avatars and loaders. Its own crate
//! (lab/Cargo.toml): 0 CI, 0 git hook, 0 tidy.
//!
//! ```sh
//! just lab                                            # the TUI
//! just lab page avatars/experiments/frogs 1.2 160 48   # 1 page as plain text (page t w h [pick] [status 1-5])
//! just lab print shape 72 34                          # 1 moai frame as ANSI text (mode w h [yaw])
//! ```
//!
//! Tabs: avatars (regi › catalog, float · geo, bio, space › solid, solid 2, outline · experiments › monolith, frogs,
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
/// <solid|solid2|outline> [from] [to].
fn print_family(args: &[String]) {
    use avatar::geo::Family;
    use gallery::{Look, Render, Source};
    let group = match args.first().map(String::as_str) {
        Some("bio") => Family::Bio,
        Some("space") => Family::Space,
        _ => Family::Geo,
    };
    let render = match args.get(1).map(String::as_str) {
        Some("solid") => Render::Solid,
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
