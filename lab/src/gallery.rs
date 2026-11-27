//! 1 avatar category as a gallery: the picked avatar in every status + its spawn on top, the
//! grid of all below (by the status and spawn filters).

use std::cell::Cell as Shared;

use crate::avatar::geo::Family;
use crate::avatar::{Avatar, Cat, STATUSES, family, geo_view, glyph as avatar_glyph, shape_name};
use crate::glyph::{BG, CORAL, Cell, INK, MUTED, mix};
use crate::species::{self, Category};
use crate::{blit, regi, spawn, write};

pub const STATUS_NAMES: [&str; 5] = ["working", "thinking", "idle", "blocked", "done"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cat(Cat),
    /// Lab only: a family (geo, bio, space) in 1 of 3 renders.
    Family(Family, Render),
    Species(Category),
}

/// How a family draws: solid2.rs (the solid tab), GEO B (outline).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Render {
    Solid2,
    Outline,
}

/// Regi catalog indices the lab gallery leaves out: 011-012 (screen · bob, screen · float).
const HIDDEN_REGI: [usize; 2] = [10, 11];

/// The catalog index of gallery slot I in CAT (regi: past the hidden ones).
fn catalog_index(cat: Cat, i: usize) -> usize {
    if cat != Cat::Regi {
        return i;
    }
    HIDDEN_REGI.iter().fold(i, |index, hidden| if index >= *hidden { index + 1 } else { index })
}

/// The look filters of a gallery.
#[derive(Clone, Copy)]
pub struct Look {
    pub eyes: Option<usize>,
    pub speed: f32,
    pub palette: usize,
}

impl Source {
    pub fn count(self) -> usize {
        match self {
            // lab: regi 011-012 (the screens) hidden; the catalog keeps its ids (the website's)
            Source::Cat(Cat::Regi) => Cat::Regi.count() - HIDDEN_REGI.len(),
            Source::Cat(cat) => cat.count(),
            Source::Family(group, _) => family(group).len(),
            Source::Species(cat) => cat.all().len(),
        }
    }

    /// The source has regi eye patterns (the eyes filter applies).
    pub fn patterned(self) -> bool {
        match self {
            Source::Cat(cat) => cat == Cat::Regi,
            Source::Family(..) => false,
            Source::Species(cat) => cat.patterned(),
        }
    }

    pub fn name(self, i: usize, look: Look) -> String {
        match self {
            Source::Cat(cat) => Avatar { cat, idx: catalog_index(cat, i), eyes: look.eyes, speed: look.speed }.name(),
            Source::Family(group, _) => shape_name(family(group)[i]),
            Source::Species(cat) => {
                let sp = &cat.all()[i];
                let eyes = look.eyes.map(|k| regi::PATTERNS[k]).or(sp.pattern);
                let eyes = eyes.map(|p| format!(" · eyes: {}", p.name())).unwrap_or_default();
                format!("{} · {}{eyes}", sp.name, sp.about)
            }
        }
    }

    /// 7x4 cells of avatar I, status S (0..5), at time T.
    pub fn cells(self, i: usize, s: usize, t: f32, look: Look) -> Vec<Cell> {
        match self {
            Source::Cat(cat) => Avatar { cat, idx: catalog_index(cat, i), eyes: look.eyes, speed: look.speed }.cells(STATUSES[s], t),
            Source::Family(group, render) => {
                let shape = family(group)[i];
                if render == Render::Solid2 {
                    return crate::solid2::shape_cells(shape, i, s, t, look.speed);
                }
                let (view, opts) = geo_view(shape, STATUSES[s], t * look.speed, i as f32 * 1.7, (t * 30.0) as usize);
                let mut cells = avatar_glyph::outline(&view, 7, 4, opts);
                crate::solid2::overlay(&mut cells, &view, view.t, opts.tint);
                cells
            }
            Source::Species(cat) => species::render(&cat.all()[i], s, t, look.eyes.map(|k| regi::PATTERNS[k]), look.palette),
        }
    }

    /// 13x6 cells of avatar I in spawn animation ANIM at time T (the agent forms, then idles).
    pub fn spawn(self, i: usize, anim: usize, t: f32, look: Look) -> Vec<Cell> {
        let snap = spawn::timing(anim).2;
        let rest = self.cells(i, 2, snap, look);
        let live = |x: f32| self.cells(i, 2, snap + x, look);
        spawn::render(anim, &rest, &live, t)
    }
}

pub struct Gallery<'a> {
    pub source: Source,
    pub pick: usize,
    pub status: Option<usize>,
    pub spawn: Option<usize>,
    pub look: Look,
    pub t: f32,
    /// Avatars per row at the last draw (for ↑↓).
    pub per_row: &'a Shared<usize>,
}

const STRIP: u16 = 9;

impl Gallery<'_> {
    pub fn draw(&self, buf: &mut ratatui::buffer::Buffer, r: ratatui::layout::Rect) {
        let n = self.source.count();
        if n == 0 {
            return;
        }
        let pick = self.pick.min(n - 1);
        let head = format!("{:>3}/{n}  {}", pick + 1, self.source.name(pick, self.look));
        write(buf, r.x, r.y, &head, CORAL);
        self.strip(buf, r.x, r.y + 2, pick);
        self.grid(buf, r.x, r.y + 2 + STRIP, r.width, r.height.saturating_sub(2 + STRIP), pick);
    }

    /// The pick in all 5 statuses, then its spawn (the spawn filter's, else 1 per loop).
    fn strip(&self, buf: &mut ratatui::buffer::Buffer, x: u16, y: u16, pick: usize) {
        for (s, name) in STATUS_NAMES.iter().enumerate() {
            let at = x + s as u16 * 11;
            blit(buf, at, y + 1, 7, &self.source.cells(pick, s, self.t, self.look));
            write(buf, at, y + 6, name, if self.status == Some(s) { CORAL } else { MUTED });
        }
        let anim = self.spawn.unwrap_or(((self.t / spawn::PERIOD) as usize * 7) % spawn::count());
        let at = x + 5 * 11 + 2;
        blit(buf, at, y, spawn::CW, &self.source.spawn(pick, anim, self.t, self.look));
        let label = format!("spawn: {}", spawn::name(anim));
        write(buf, at, y + 6, &label, if self.spawn.is_some() { CORAL } else { MUTED });
        let rule: String = "─".repeat(5 * 11 + 2 + spawn::CW);
        write(buf, x, y + STRIP - 2, &rule, mix(BG, MUTED, 0.4));
    }

    fn grid(&self, buf: &mut ratatui::buffer::Buffer, x: u16, y: u16, width: u16, height: u16, pick: usize) {
        let n = self.source.count();
        let (cw, ch) = if self.spawn.is_some() { (spawn::CW as u16 + 2, spawn::CH as u16 + 2) } else { (10, 5) };
        let per_row = ((width + 3) / cw).max(1) as usize;
        self.per_row.set(per_row);
        let rows_fit = (height / ch).max(1) as usize;
        let first_row = (pick / per_row).saturating_sub(rows_fit - 1);
        let dim = mix(BG, MUTED, 0.6);
        for i in first_row * per_row..n.min((first_row + rows_fit) * per_row) {
            let (col, row) = ((i % per_row) as u16, (i / per_row - first_row) as u16);
            let (cx, cy) = (x + col * cw, y + row * ch);
            let s = self.status.unwrap_or(i % STATUS_NAMES.len());
            // each its own phase: the spawns do not all start at once
            let cells = match self.spawn {
                Some(anim) => self.source.spawn(i, anim, self.t + i as f32 * 0.37, self.look),
                None => self.source.cells(i, s, self.t, self.look),
            };
            let w = if self.spawn.is_some() { spawn::CW } else { 7 };
            blit(buf, cx, cy, w, &cells);
            let label = format!("{:03}", i + 1);
            write(buf, cx, cy + ch - 1, &label, if i == pick { CORAL } else { dim });
            if i == pick {
                write(buf, cx + 4, cy + ch - 1, "◂", INK);
            }
        }
    }
}
