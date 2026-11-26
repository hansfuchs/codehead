//! The pages that are not galleries: regi float, the monolith stone, loaders.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use crate::app::{App, FWINDOW, REGI_AVATAR, SPEEDS, float_picks};
use crate::gallery::STATUS_NAMES;
use crate::glyph::{self, BG, CORAL, INK, MODES, MUTED, Opts};
use crate::sdf::{self, Shape, View};
use crate::{blit, fx, mono, regi, write};

impl App {
    /// Line modes for the regi float, side by side: 1 column per mode, 1 row per avatar (REGI's,
    /// then 4 random). Under each: the changes of the last FWINDOW s, the dots per change (a
    /// whole-outline jump: many dots at once, then a long hold).
    pub fn floats(&mut self, buf: &mut Buffer, r: Rect) {
        let s = self.status.unwrap_or(2);
        let key = (self.fseed, self.status, self.speed);
        if key != self.fkey {
            self.fkey = key;
            self.fhist.clear();
        }
        let picks = float_picks(self.fseed);
        let speed = SPEEDS[self.speed];
        let head = format!("float · line modes  ·  {}  ·  float {}x  ·  REGI + 4 random", STATUS_NAMES[s], speed);
        write(buf, r.x, r.y, &head, CORAL);
        write(buf, r.x, r.y + 1, "under each: changes in the last 4 s · steps per change (dots flipped + cells retoned; many steps, few changes: jumps)", MUTED);
        let (lw, cw) = (24u16, 20u16);
        // the modes in view: as many as fit, from fcol (←→)
        let fit = ((r.width.saturating_sub(lw) / cw) as usize).clamp(1, regi::LINES.len());
        let first = self.fcol.min(regi::LINES.len() - fit);
        let shown = first..first + fit;
        if fit < regi::LINES.len() {
            let more = format!("modes {}-{} of {} (←→)", first + 1, first + fit, regi::LINES.len());
            write(buf, r.x, r.y + 2, &more, MUTED);
        }
        for (c, lines) in regi::LINES.iter().enumerate().filter(|(c, _)| shown.contains(c)) {
            let x = r.x + lw + (c - first) as u16 * cw;
            write(buf, x, r.y + 2, lines.name(), INK);
            write(buf, x, r.y + 3, lines.about(), MUTED);
        }
        let dim = glyph::mix(BG, MUTED, 0.6);
        for (row, &i) in picks.iter().enumerate() {
            let a = &regi::all()[i];
            let y = r.y + 5 + row as u16 * 6;
            if y + 5 > r.bottom() {
                break;
            }
            let eyes = (row == 0).then_some(REGI_AVATAR.1);
            let look = regi::Look { pattern: eyes.map(|k| regi::PATTERNS[k]), speed };
            let regi::Kind::Solid(solid, motion) = a.kind;
            let title = if row == 0 { format!("REGI · regi:{i}") } else { format!("regi:{i}") };
            write(buf, r.x, y, &title, if row == 0 { CORAL } else { INK });
            write(buf, r.x, y + 1, solid.name(), MUTED);
            write(buf, r.x, y + 2, &format!("{motion:?}").to_lowercase(), MUTED);
            write(buf, r.x, y + 3, look.pattern.unwrap_or(a.pattern).name(), dim);
            for (c, &lines) in regi::LINES.iter().enumerate().filter(|(c, _)| shown.contains(c)) {
                let x = r.x + lw + (c - first) as u16 * cw;
                let cells = regi::render_lines(a, s, self.t, &look, lines);
                blit(buf, x, y, 7, &cells);
                let (prev, log) = self.fhist.entry((row, c)).or_default();
                if !prev.is_empty() {
                    let n: u32 = cells.iter().zip(prev.iter()).map(|(a, b)| ((a.ch as u32) ^ (b.ch as u32)).count_ones() + u32::from(a.ch == b.ch && a.fg != b.fg)).sum();
                    if n > 0 {
                        log.push_back((self.t, n));
                    }
                }
                *prev = cells;
                while log.front().is_some_and(|&(t, _)| t < self.t - FWINDOW) {
                    log.pop_front();
                }
                let dots: u32 = log.iter().map(|&(_, n)| n).sum();
                let per = if log.is_empty() { 0.0 } else { dots as f32 / log.len() as f32 };
                write(buf, x, y + 4, &format!("{:>2} ch · {per:.1} steps", log.len()), dim);
            }
        }
    }


    /// Monoliths: 1 design at a time, the moai page's render modes.
    pub fn monolith(&self, buf: &mut Buffer, r: Rect) {
        let all = mono::all();
        mono::STATUS.store(
            self.status.unwrap_or(0),
            std::sync::atomic::Ordering::Relaxed,
        );
        let mode = MODES[self.mode];
        let h = r.height.saturating_sub(3) as usize;
        let w = (h * 2).min(r.width as usize);
        let idx = self.mpick * regi::PATTERNS.len() + self.epat;
        let mut v = View::new(Shape::Mono(idx as u16));
        v.yaw = 0.35 + self.yaw + 0.3 * (self.t * 0.35).sin();
        v.pitch = -0.2 + self.pitch;
        v.light = sdf::V(0.35, 0.9, 0.35).norm();
        v.rim = 0.04;
        v.t = self.t;
        let mut o = Opts::new(mode);
        o.tint = self.tint;
        let cells = glyph::render(&v, w, h, o);
        let x0 = r.x + (r.width - w as u16) / 2;
        blit(buf, x0, r.y, w, &cells);
        let status = STATUS_NAMES[self.status.unwrap_or(0)];
        let label = format!(
            "{:>2}/{}  {}  ·  {}  ·  {}",
            self.mpick + 1,
            mono::BODIES.len(),
            all[idx].name(),
            status,
            mode.name()
        );
        write(
            buf,
            r.x + (r.width.saturating_sub(label.chars().count() as u16)) / 2,
            r.y + h as u16 + 1,
            &label,
            MUTED,
        );
    }

    pub fn loader_page(&mut self, buf: &mut Buffer, r: Rect) {
        for (i, (name, about)) in fx::NAMES.iter().enumerate() {
            let y = r.y + i as u16 * 2;
            write(buf, r.x, y, name, INK);
            let row = self.loaders.draw(i, self.t);
            blit(buf, r.x + 14, y, row.len().max(1), &row);
            write(buf, r.x + 14 + 34, y, about, MUTED);
        }
    }
}
