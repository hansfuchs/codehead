//! The lab TUI: tab bars on top (1 per level of the tab tree), filter rows below them, then the
//! page. Arrow keys only: ↑↓ move the focus from row to row (into the page last), ←→ change the
//! focused row (a tab, a filter value) or act in the page.

use std::collections::{HashMap, VecDeque};

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;

use crate::avatar::Cat;
use crate::avatar::geo::Family;
use crate::gallery::{Gallery, Look, Render, STATUS_NAMES, Source};
use crate::glyph::{BG, CORAL, Cell, INK, MODES, MUTED, Tint, mix};
use crate::nav::Nav;
use crate::{big, colors, fx, mono, put, regi, spawn, tokens, write};

/// REGI's avatar (`regi:36 eyes=11`), the 1st row of the float page.
pub const REGI_AVATAR: (usize, usize) = (36, 11);

/// The float page counts the changes of the last 4 s.
pub const FWINDOW: f32 = 4.0;

/// The float speeds.
pub const SPEEDS: [f32; 5] = [1.0, 0.5, 0.25, 2.0, 3.0];

/// REGI's avatar, then 4 distinct random ones of SEED.
pub fn float_picks(seed: u64) -> Vec<usize> {
    let n = regi::all().len();
    let mut out = vec![REGI_AVATAR.0];
    let mut k = 0;
    while out.len() < 5 {
        let i = ((regi::hash(seed.wrapping_mul(97).wrapping_add(k)) * n as f32) as usize).min(n - 1);
        if !out.contains(&i) {
            out.push(i);
        }
        k += 1;
    }
    out
}

/// A filter row: a value of the page that ←→ changes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Status,
    Spawn,
    Eyes,
    Speed,
    Design,
    StoneEyes,
    Mode,
    Tint,
    Size,
    Layout,
    Lines,
    Tail,
    Colors,
    Theme,
    Mix,
    Owner,
    AgentText,
    Gigas,
}

type FloatHistory = HashMap<(usize, usize), (Vec<Cell>, VecDeque<(f32, u32)>)>;

pub struct App {
    pub nav: Nav,
    /// The focused row: 0.. the tab bars, then the filters, then the page.
    pub focus: usize,
    pub mode: usize,
    pub tint: Tint,
    pub paused: bool,
    pub t: f32,
    pub yaw: f32,
    pub pitch: f32,
    /// None: mixed (each avatar its own status).
    pub status: Option<usize>,
    /// Per gallery page: the picked avatar.
    pub picks: HashMap<String, usize>,
    /// Eye pattern for all (None: each its own).
    pub eyes: Option<usize>,
    pub speed: usize,
    /// Spawn animation for the grid (None: off).
    pub spawn: Option<usize>,
    /// Monolith page: the design, the eye pattern.
    pub mpick: usize,
    pub epat: usize,
    pub per_row: std::cell::Cell<usize>,
    pub loaders: fx::Loaders,
    pub frame: usize,
    /// Float page: the seed of the 4 random avatars (r: next), the 1st line mode in view.
    pub fseed: u64,
    pub fcol: usize,
    /// Float page: per (row, line mode) the last cells and the changes (t, dots) of the last
    /// FWINDOW seconds; its key (seed, status, speed) clears it when one of them changes.
    pub fhist: FloatHistory,
    pub fkey: (u64, Option<usize>, usize),
    /// Big page: the size, the layout, the line mode.
    pub bsize: usize,
    pub blayout: usize,
    pub bline: usize,
    /// Tokens page: the ctx tail, the colors.
    pub ttail: usize,
    pub tcolor: usize,
    /// Colors page: theme, mix, owner bg, agent text, GIGAS's color.
    pub colors: colors::Picks,
    /// App tab: why the stage is empty (the mock world failed).
    pub note: String,
}

fn cycle(value: usize, n: usize, delta: i32) -> usize {
    (value as i32 + delta).rem_euclid(n.max(1) as i32) as usize
}

/// None, Some(0..n) as 1 ring of n + 1 values.
fn cycle_opt(value: Option<usize>, n: usize, delta: i32) -> Option<usize> {
    let at = value.map_or(0, |v| v + 1);
    cycle(at, n + 1, delta).checked_sub(1)
}

impl App {
    pub fn new() -> App {
        App {
            nav: Nav::default(),
            focus: 0,
            mode: 0,
            tint: Tint::Ink,
            paused: false,
            t: 0.0,
            yaw: 0.0,
            pitch: 0.0,
            status: None,
            picks: HashMap::new(),
            eyes: None,
            speed: 0,
            spawn: None,
            mpick: 0,
            epat: 0,
            per_row: std::cell::Cell::new(1),
            loaders: fx::Loaders::new(),
            frame: 0,
            fseed: std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0),
            fcol: 0,
            fhist: HashMap::new(),
            fkey: (0, None, 0),
            bsize: 0,
            blayout: 0,
            bline: 0,
            ttail: 0,
            tcolor: 0,
            colors: colors::Picks::default(),
            note: String::new(),
        }
    }

    /// The gallery source of the page in view (None: not a gallery).
    fn source(&self) -> Option<Source> {
        Some(match self.nav.leaf().as_str() {
            "avatars/regi/catalog" => Source::Cat(Cat::Regi),
            "avatars/geo/solid" => Source::Family(Family::Geo, Render::Solid2),
            "avatars/geo/outline" => Source::Family(Family::Geo, Render::Outline),
            "avatars/bio/solid" => Source::Family(Family::Bio, Render::Solid2),
            "avatars/bio/outline" => Source::Family(Family::Bio, Render::Outline),
            "avatars/space/solid" => Source::Family(Family::Space, Render::Solid2),
            "avatars/space/outline" => Source::Family(Family::Space, Render::Outline),
            _ => return None,
        })
    }

    pub fn filters(&self) -> Vec<Filter> {
        if let Some(source) = self.source() {
            let mut out = vec![Filter::Status, Filter::Spawn];
            if source.patterned() {
                out.push(Filter::Eyes);
            }
            match source {
                Source::Cat(_) | Source::Family(..) => out.push(Filter::Speed),
            }
            return out;
        }
        match self.nav.leaf().as_str() {
            "avatars/regi/float" => vec![Filter::Status, Filter::Speed],
            "experiments/monolith" => vec![Filter::Design, Filter::StoneEyes, Filter::Mode, Filter::Tint, Filter::Status],
            "experiments/big" => vec![Filter::Size, Filter::Layout, Filter::Lines, Filter::Status],
            "experiments/tokens" => vec![Filter::Tail, Filter::Colors],
            "experiments/colors" => vec![Filter::Theme, Filter::Mix, Filter::Owner, Filter::AgentText, Filter::Gigas],
            _ => vec![],
        }
    }

    /// The label, the values and the current value of FILTER.
    fn filter_values(&self, filter: Filter) -> (&'static str, Vec<String>, usize) {
        let names = |list: &[&str]| list.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let opt = |first: &str, rest: Vec<String>, value: Option<usize>| {
            let mut all = vec![first.to_string()];
            all.extend(rest);
            (all, value.map_or(0, |v| v + 1))
        };
        match filter {
            Filter::Status => {
                let (values, at) = opt("mixed", names(&STATUS_NAMES), self.status);
                ("status", values, at)
            }
            Filter::Spawn => {
                let (values, at) = opt("off", (0..spawn::count()).map(|i| spawn::name(i).to_string()).collect(), self.spawn);
                ("spawn", values, at)
            }
            Filter::Eyes => {
                let (values, at) = opt("own", regi::PATTERNS.iter().map(|p| p.name().to_string()).collect(), self.eyes);
                ("eyes", values, at)
            }
            Filter::Speed => ("float", SPEEDS.iter().map(|s| format!("{s}x")).collect(), self.speed),
            Filter::Design => ("design", mono::BODIES.iter().map(|b| b.name().to_string()).collect(), self.mpick),
            Filter::StoneEyes => ("eyes", regi::PATTERNS.iter().map(|p| p.name().to_string()).collect(), self.epat),
            Filter::Mode => ("mode", MODES.iter().map(|m| m.name().to_string()).collect(), self.mode),
            Filter::Tint => ("tint", names(&["ink", "coral"]), usize::from(self.tint != Tint::Ink)),
            Filter::Size => ("size", big::SIZES.iter().map(|s| s.0.to_string()).collect(), self.bsize),
            Filter::Layout => ("layout", big::LAYOUTS[self.bsize].iter().map(|l| l.0.to_string()).collect(), self.blayout),
            Filter::Lines => ("lines", regi::LINES.iter().map(|l| l.name().to_string()).collect(), self.bline),
            Filter::Tail => ("ctx tail", names(&tokens::TAILS), self.ttail),
            Filter::Colors => ("colors", names(&tokens::COLORS), self.tcolor),
            Filter::Theme => ("theme", colors::THEMES.iter().map(|t| t.name.to_string()).collect(), self.colors.theme),
            Filter::Mix => ("agent bg", colors::MIXES.iter().map(|m| format!("{m}%")).collect(), self.colors.mix),
            Filter::Owner => ("owner bg", names(&colors::OWNERS), self.colors.owner),
            Filter::AgentText => ("agent text", names(&colors::TEXTS), self.colors.text),
            Filter::Gigas => ("GIGAS", colors::PALETTE.iter().map(|c| c.0.to_string()).collect(), self.colors.gigas),
        }
    }

    pub fn filter_step(&mut self, filter: Filter, delta: i32) {
        match filter {
            Filter::Status => self.status = cycle_opt(self.status, STATUS_NAMES.len(), delta),
            Filter::Spawn => self.spawn = cycle_opt(self.spawn, spawn::count(), delta),
            Filter::Eyes => self.eyes = cycle_opt(self.eyes, regi::PATTERNS.len(), delta),
            Filter::Speed => self.speed = cycle(self.speed, SPEEDS.len(), delta),
            Filter::Design => self.mpick = cycle(self.mpick, mono::BODIES.len(), delta),
            Filter::StoneEyes => self.epat = cycle(self.epat, regi::PATTERNS.len(), delta),
            Filter::Mode => self.mode = cycle(self.mode, MODES.len(), delta),
            Filter::Tint => self.tint = if self.tint == Tint::Ink { Tint::Coral } else { Tint::Ink },
            Filter::Size => self.bsize = cycle(self.bsize, big::SIZES.len(), delta),
            Filter::Layout => self.blayout = cycle(self.blayout, big::LAYOUTS[0].len(), delta),
            Filter::Lines => self.bline = cycle(self.bline, regi::LINES.len(), delta),
            Filter::Tail => self.ttail = cycle(self.ttail, tokens::TAILS.len(), delta),
            Filter::Colors => self.tcolor = cycle(self.tcolor, tokens::COLORS.len(), delta),
            Filter::Theme => self.colors.theme = cycle(self.colors.theme, colors::THEMES.len(), delta),
            Filter::Mix => self.colors.mix = cycle(self.colors.mix, colors::MIXES.len(), delta),
            Filter::Owner => self.colors.owner = cycle(self.colors.owner, colors::OWNERS.len(), delta),
            Filter::AgentText => self.colors.text = cycle(self.colors.text, colors::TEXTS.len(), delta),
            Filter::Gigas => self.colors.gigas = cycle(self.colors.gigas, colors::PALETTE.len(), delta),
        }
    }

    /// Rows: the tab bars, the filters, the page (last).
    fn rows(&self) -> (usize, usize) {
        (self.nav.levels().len(), self.filters().len())
    }

    fn page_row(&self) -> usize {
        let (bars, filters) = self.rows();
        bars + filters
    }

    pub fn pick(&self) -> usize {
        self.picks.get(&self.nav.leaf()).copied().unwrap_or(0)
    }

    fn set_pick(&mut self, pick: usize) {
        self.picks.insert(self.nav.leaf(), pick);
    }

    /// Arrow key CODE in the page. False: the page does not take it (↑ at its top: the focus
    /// goes up).
    fn page_key(&mut self, code: KeyCode) -> bool {
        if let Some(source) = self.source() {
            let (pick, n, per_row) = (self.pick(), source.count(), self.per_row.get());
            let next = match code {
                KeyCode::Left => pick.saturating_sub(1),
                KeyCode::Right => (pick + 1).min(n - 1),
                KeyCode::Down => (pick + per_row).min(n - 1),
                KeyCode::Up if pick >= per_row => pick - per_row,
                _ => return false,
            };
            self.set_pick(next);
            return true;
        }
        match (self.nav.leaf().as_str(), code) {
            ("avatars/regi/float", KeyCode::Left) => self.fcol = self.fcol.saturating_sub(1),
            ("avatars/regi/float", KeyCode::Right) => self.fcol = (self.fcol + 1).min(regi::LINES.len() - 1),
            ("experiments/monolith", KeyCode::Left) => self.yaw -= 0.15,
            ("experiments/monolith", KeyCode::Right) => self.yaw += 0.15,
            ("experiments/monolith", KeyCode::Down) => self.pitch += 0.1,
            _ => return false,
        }
        true
    }

    /// Key CODE. True: quit.
    pub fn key(&mut self, code: KeyCode) -> bool {
        let (bars, filters) = self.rows();
        let page = bars + filters;
        self.focus = self.focus.min(page);
        match code {
            KeyCode::Char('q') => return true,
            KeyCode::Esc if self.focus == 0 => return true,
            KeyCode::Esc => self.focus = 0,
            KeyCode::Tab => self.nav.cycle(1),
            KeyCode::BackTab => self.nav.cycle(-1),
            KeyCode::Char(' ') => self.paused = !self.paused,
            KeyCode::Char('s') => self.filter_step(Filter::Status, 1),
            KeyCode::Char('e') => self.filter_step(if self.nav.leaf() == "experiments/monolith" { Filter::StoneEyes } else { Filter::Eyes }, 1),
            KeyCode::Char('f') => self.filter_step(Filter::Speed, 1),
            KeyCode::Char('p') => self.filter_step(Filter::Spawn, 1),
            KeyCode::Char('m') => self.filter_step(Filter::Mode, 1),
            KeyCode::Char('t') => self.filter_step(Filter::Tint, 1),
            KeyCode::Char('l') => self.filter_step(Filter::Lines, 1),
            KeyCode::Char('r') => self.fseed = self.fseed.wrapping_add(1),
            KeyCode::Up if self.focus == page && self.page_key(code) => {}
            KeyCode::Up => self.focus = self.focus.saturating_sub(1),
            // an app page: enter goes straight into the scene
            KeyCode::Enter if self.on_stage() => self.focus = page,
            KeyCode::Down | KeyCode::Enter if self.focus < page => self.focus += 1,
            KeyCode::Left | KeyCode::Right => {
                let delta = if code == KeyCode::Left { -1 } else { 1 };
                if self.focus < bars {
                    self.nav.step(self.focus, delta);
                } else if self.focus < page {
                    self.filter_step(self.filters()[self.focus - bars], delta);
                } else {
                    self.page_key(code);
                }
            }
            KeyCode::Down => {
                self.page_key(code);
            }
            _ => {}
        }
        // a new page can have fewer rows
        self.focus = self.focus.min(self.page_row());
        false
    }

    /// The page is a scene of the app tab: codehead's own screen below the lab's rows.
    pub fn on_stage(&self) -> bool {
        self.nav.leaf().starts_with("app/")
    }

    /// The focus row of the scene.
    pub fn stage_row(&self) -> usize {
        self.page_row()
    }

    /// The area of the scene: below the tab bars, above the keys row.
    pub fn stage_area(&self, area: Rect) -> Rect {
        let top = self.page_row() as u16 + 1;

        Rect { x: 0, y: top, width: area.width, height: area.height.saturating_sub(top + 1) }
    }

    pub fn draw(&mut self, buf: &mut Buffer, area: Rect) {
        for y in area.top()..area.bottom() {
            for x in area.left()..area.right() {
                put(buf, x, y, Cell::BLANK);
            }
        }
        let mut y = 0;
        for (level, (_, kids, pick)) in self.nav.levels().iter().enumerate() {
            let names: Vec<String> = kids.iter().map(|k| k.name.to_string()).collect();
            self.chips(buf, y, "", &names, *pick, self.focus == level, area.width);
            y += 1;
        }
        write(buf, area.width.saturating_sub(16), 0, "codehead · lab", MUTED);
        let bars = y as usize;
        for (i, filter) in self.filters().into_iter().enumerate() {
            let (label, values, at) = self.filter_values(filter);
            self.chips(buf, y, label, &values, at, self.focus == bars + i, area.width);
            y += 1;
        }
        let on_page = self.focus == self.page_row();
        if self.on_stage() {
            // the stage draws the page (main.rs): codehead's own screen
            write(buf, 2, y, &self.note, CORAL);
            let keys = if on_page { "the keys are the screen's · esc esc: back to the tab bars" } else { "↓ / enter / click: into the screen · ←→ change · tab next page · q quit" };
            write(buf, 2, area.height.saturating_sub(1), keys, MUTED);
            write(buf, 0, area.height.saturating_sub(1), if on_page { "▸" } else { " " }, CORAL);
            return;
        }
        let marker = if on_page { "▸" } else { " " };
        write(buf, 0, y + 1, marker, CORAL);
        let body = Rect { x: 2, y: y + 1, width: area.width.saturating_sub(4), height: area.height.saturating_sub(y + 3) };
        self.page(buf, body);
        let keys = if on_page {
            format!("↑↓←→ {} · esc tabs · tab next page · space pause · q quit", self.page_keys())
        } else {
            "↑↓ row · ←→ change · ↓ into the page · tab next page · s status · p spawn · space pause · q quit".to_string()
        };
        write(buf, 2, area.height.saturating_sub(1), &keys, MUTED);
    }

    fn page_keys(&self) -> &'static str {
        if self.source().is_some() {
            return "pick (↑ at the top: filters)";
        }
        match self.nav.leaf().as_str() {
            "avatars/regi/float" => "←→ line modes · r new avatars",
            "experiments/monolith" => "←→ turn · ↓ tilt",
            "experiments/big" => "r new crew",
            _ => "",
        }
    }

    /// 1 row of chips: LABEL, then VALUES with AT picked. FOCUS: the row the arrows change. A row
    /// too long for WIDTH: ‹ value › i/n.
    #[allow(clippy::too_many_arguments)]
    fn chips(&self, buf: &mut Buffer, y: u16, label: &str, values: &[String], at: usize, focus: bool, width: u16) {
        write(buf, 0, y, if focus { "▸" } else { " " }, CORAL);
        let mut x = 2;
        if !label.is_empty() {
            write(buf, x, y, label, if focus { INK } else { MUTED });
            x += 10;
        }
        let total: usize = values.iter().map(|v| v.chars().count() + 3).sum();
        let picked_bg = if focus { CORAL } else { mix(BG, MUTED, 0.35) };
        let picked_fg = if focus { BG } else { INK };
        let chip = |buf: &mut Buffer, x: u16, text: &str, on: bool| {
            let text = format!(" {text} ");
            for (j, ch) in text.chars().enumerate() {
                let cell = if on { Cell { ch, fg: picked_fg, bg: Some(picked_bg) } } else { Cell { ch, fg: MUTED, bg: None } };
                put(buf, x + j as u16, y, cell);
            }
            text.chars().count() as u16
        };
        if (x as usize + total) < width.saturating_sub(18) as usize {
            for (i, value) in values.iter().enumerate() {
                x += chip(buf, x, value, i == at) + 1;
            }
            return;
        }
        write(buf, x, y, "‹", if focus { CORAL } else { MUTED });
        x += 1 + chip(buf, x + 1, &values[at], true);
        write(buf, x + 1, y, "›", if focus { CORAL } else { MUTED });
        write(buf, x + 4, y, &format!("{}/{}", at + 1, values.len()), mix(BG, MUTED, 0.6));
    }

    fn page(&mut self, buf: &mut Buffer, body: Rect) {
        if let Some(source) = self.source() {
            let look = Look { eyes: self.eyes, speed: SPEEDS[self.speed] };
            let gallery = Gallery { source, pick: self.pick(), status: self.status, spawn: self.spawn, look, t: self.t, per_row: &self.per_row };
            gallery.draw(buf, body);
            return;
        }
        match self.nav.leaf().as_str() {
            "avatars/regi/float" => self.floats(buf, body),
            "experiments/loaders" => self.loader_page(buf, body),
            "experiments/monolith" => self.monolith(buf, body),
            "experiments/big" => big::Big {
                t: self.t,
                size: self.bsize,
                layout: self.blayout,
                lines: regi::LINES[self.bline],
                crew: &float_picks(self.fseed),
                status: self.status,
                regi_eyes: REGI_AVATAR.1,
            }
            .draw(buf, body),
            "experiments/tokens" => tokens::Tokens { t: self.t, tail: self.ttail, color: self.tcolor }.draw(buf, body),
            "experiments/colors" => colors::Colors { picks: &self.colors }.draw(buf, body),
            _ => {}
        }
    }
}
