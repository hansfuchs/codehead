//! What agents do, over the editor's cells: the tint of a file an agent has, its new lines that
//! dissolve in, the row below, the question for the owner.

use std::path::Path;
use std::time::{Duration, Instant};

use ratatui::buffer::{Buffer, Cell};
use ratatui::layout::{Margin, Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph, Widget};

use super::locks::Locks;
use super::marks::{self, Seen};
use super::row::{self, Live, Words};
use super::turns::{Held, Turn, Why};
use crate::ui::dissolve;
use crate::ui::theme;

/// How much of the agent's color is in a cell.
const LOCKED: f32 = 0.16;
const EDITED: f32 = 0.36;
const LEFT: f32 = 0.18;
const STATUS: f32 = 0.3;

/// The row's text holds at least this long: 1 that flickers pulls the eyes off the code.
const HOLD: Duration = Duration::from_secs(2);
/// Below this height the row takes 0 line of the editor.
const LOW: u16 = 8;
const QUESTION: (u16, u16) = (48, 6);

#[derive(Default)]
pub(super) struct Overlay {
    /// The editor's cells of the last frame, while an agent has files in it.
    shown: Option<Buffer>,
    morph: Option<(Buffer, Instant)>,
    /// What the editor had read by then.
    version: u64,
    words: Option<(Instant, Words)>,
    /// The lines the row takes from the editor.
    rows: u16,
    /// The question's "yes".
    pub(super) yes: Rect,
}

impl Overlay {
    /// The part of AREA that is the editor's.
    pub(super) fn editor(&self, area: Rect) -> Rect {
        Rect {
            height: area.height.saturating_sub(self.rows),
            ..area
        }
    }

    /// WORDS in the last row of AREA; the rest is the editor's.
    pub(super) fn row(
        &mut self,
        buf: &mut Buffer,
        area: Rect,
        words: Option<&Words>,
        live: Live,
        now: Instant,
    ) -> Rect {
        let stays = self.words.as_ref().is_some_and(|(since, shown)| match words {
            // the live view stays at the last edit after the agents left
            None => live == Live::Shows,
            Some(words) => {
                let urgent = words.asks || shown.asks || words.live != shown.live;

                words == shown || !urgent && now - *since < HOLD
            }
        });

        if !stays {
            self.words = words.map(|words| (now, words.clone()));
        }

        self.rows = u16::from(self.words.is_some() && area.height >= LOW);

        let editor = self.editor(area);

        if let Some((_, words)) = self.words.as_ref().filter(|_| self.rows > 0) {
            draw_row(buf, Rect::new(area.x, editor.bottom(), area.width, 1), words);
        }

        editor
    }

    /// The files of ROOT that agents have or left lines in, where AREA shows them; VERSION: how often the
    /// editor read files again.
    pub(super) fn paint(&mut self, buf: &mut Buffer, area: Rect, locks: &Locks, root: &Path, version: u64) {
        let files = locks.marked(root);

        if files.is_empty() {
            self.shown = None;
            self.morph = None;
            self.version = version;
            return;
        }

        let found: Vec<(&Turn, &Held, Vec<Seen>)> = files
            .into_iter()
            .filter_map(|(turn, held)| Some((turn, held, marks::find(buf, area, &held.file, held.text.as_ref()?))))
            .collect();

        self.dissolve(buf, area, &found, version);

        let bold = locks.blinks(Instant::now());

        for (turn, held, panes) in &found {
            mark(buf, panes, held, &turn.who.agent, bold);
        }
    }

    /// New text in the editor: the lines an agent changed come in as a short morph, the rest at once.
    fn dissolve(&mut self, buf: &mut Buffer, area: Rect, found: &[(&Turn, &Held, Vec<Seen>)], version: u64) {
        let fresh = dissolve::grab(buf, area);
        let before = self.shown.replace(fresh.clone());

        if std::mem::replace(&mut self.version, version) != version && crate::domain::motion::on() {
            self.morph = before
                .filter(|before| before.area == fresh.area)
                .map(|before| (before, Instant::now()));
        }

        let Some((from, since)) = self.morph.take_if(|(_, since)| since.elapsed() < dissolve::TIME) else {
            self.morph = None;
            return;
        };

        let progress = since.elapsed().as_secs_f32() / dissolve::TIME.as_secs_f32();
        let mixed = dissolve::mix(&from, &fresh, progress);

        dissolve::keep_alive();

        for at in found.iter().flat_map(|(_, held, panes)| edited_cells(held, panes)) {
            buf[at].clone_from(&mixed[(at.x - area.x, at.y - area.y)]);
        }

        self.morph = Some((from, since));
    }

    /// The question that waits for the owner, in the corner of AREA away from the CURSOR.
    pub(super) fn question(&mut self, buf: &mut Buffer, area: Rect, cursor: Option<Position>, words: Option<Question>) {
        self.yes = Rect::default();

        let Some(question) = words.filter(|_| area.width > QUESTION.0 + 4 && area.height > QUESTION.1 + 4) else {
            return;
        };

        let spot = away(area, cursor);
        let pill = theme::pill().add_modifier(Modifier::BOLD);
        let title = theme::fg(theme::pal().yellow).add_modifier(Modifier::BOLD);

        let lines = vec![
            Line::styled(question.title, title),
            Line::styled(question.detail, theme::muted()),
            Line::default(),
            Line::from(vec![
                Span::styled(" ctrl+enter ", pill),
                Span::styled(format!(" {}", question.yes), theme::bold()),
                Span::styled(" · or type on", theme::muted()),
            ]),
        ];

        let inner = spot.inner(Margin::new(2, 1));

        Clear.render(spot, buf);
        Paragraph::new("").style(theme::panel()).render(spot, buf);
        Paragraph::new(lines).style(theme::panel()).render(inner, buf);

        self.yes = Rect::new(inner.x, inner.y + 3, 13 + question.yes.len() as u16, 1);
    }
}

pub(super) struct Question {
    title: String,
    detail: &'static str,
    yes: &'static str,
}

impl Question {
    /// The question for ROOT whose time has come.
    pub(super) fn of(locks: &Locks, root: &Path, now: Instant) -> Option<Self> {
        let (turn, held, ask) = locks.question(root, now)?;

        Some(Self {
            title: format!("{} needs {}", turn.who.agent, row::name(&held.file)),
            detail: match ask.why {
                Why::Unsaved => "It has edits you have not saved.",
                Why::Spent => "It had the file for 2 minutes already.",
                Why::Here | Why::Busy => "Your cursor is in it.",
            },
            yes: row::yes(ask.why),
        })
    }
}

fn away(area: Rect, cursor: Option<Position>) -> Rect {
    let (width, height) = QUESTION;
    let at = cursor.unwrap_or(area.as_position());
    let left = at.x >= area.x + area.width / 2;
    let top = at.y >= area.y + area.height / 2;

    Rect {
        x: if left { area.x + 1 } else { area.right() - width - 1 },
        y: if top { area.y + 1 } else { area.bottom() - height - 2 },
        width,
        height,
    }
}

/// The color of the agent NAME.
pub(super) fn agent_color(name: &str) -> Color {
    let agent = crate::domain::agents::cached()
        .into_iter()
        .find(|agent| agent.name == name);

    crate::domain::agents::color(agent.and_then(|agent| agent.color).as_deref())
}

fn pill(color: Color) -> Style {
    Style::new()
        .fg(theme::pal().on_accent)
        .bg(color)
        .add_modifier(Modifier::BOLD)
}

fn draw_row(buf: &mut Buffer, area: Rect, words: &Words) {
    theme::fill(buf, area, theme::pal().surface0);

    let left = Line::from(vec![
        Span::styled(format!(" {} ", words.agent), pill(agent_color(&words.agent))),
        Span::styled(format!(" {}", words.text), theme::text()),
    ]);
    let room = area.width.saturating_sub(left.width() as u16 + 2);
    let hint = Line::from(theme::hints(theme::fit_hints(&words.hint, room)));
    let width = hint.width() as u16;

    buf.set_line(area.x, area.y, &left, area.width);
    buf.set_line(area.right().saturating_sub(width + 1), area.y, &hint, width);
}

/// The cells of the lines HELD's last edit left.
fn edited_cells(held: &Held, panes: &[Seen]) -> Vec<Position> {
    panes
        .iter()
        .flat_map(|seen| seen.rows.iter().map(move |row| (seen, row)))
        .filter(|(_, (_, line))| is_edited(held, *line))
        .flat_map(|(seen, (y, _))| (seen.x..seen.x + seen.width).map(|x| Position::new(x, *y)))
        .collect()
}

fn is_edited(held: &Held, line: u32) -> bool {
    held.change
        .as_ref()
        .is_some_and(|change| (change.first..=change.last).contains(&line))
}

/// HELD of AGENT in the PANES that show it.
fn mark(buf: &mut Buffer, panes: &[Seen], held: &Held, agent: &str, bold: bool) {
    let color = agent_color(agent);

    for seen in panes {
        tint_pane(buf, seen, held, color);

        if held.locked() {
            status(buf, seen, agent, color, bold);
        }
    }
}

fn tint_pane(buf: &mut Buffer, seen: &Seen, held: &Held, color: Color) {
    let locked = held.locked();

    for (y, line) in &seen.rows {
        let amount = match (is_edited(held, *line), locked) {
            (true, true) => EDITED,
            (true, false) => LEFT,
            (false, true) => LOCKED,
            (false, false) => continue,
        };

        (seen.x..seen.x + seen.width).for_each(|x| tint(&mut buf[(x, *y)], color, amount));
    }
}

fn tint(cell: &mut Cell, color: Color, amount: f32) {
    let ground = if cell.bg == Color::Reset {
        theme::pal().base
    } else {
        cell.bg
    };

    cell.bg = crate::domain::palette::tint(color, ground, amount);
}

/// The status row of a file AGENT has: its name over the mode, "locked" at the right.
fn status(buf: &mut Buffer, seen: &Seen, agent: &str, color: Color, bold: bool) {
    let label = " locked ";
    let (name, right) = (format!(" {agent} "), seen.x + seen.width);

    (seen.x..right).for_each(|x| tint(&mut buf[(x, seen.status)], color, STATUS));
    buf.set_stringn(seen.x, seen.status, &name, usize::from(seen.width), pill(color));

    if usize::from(seen.width) < name.len() + label.len() {
        return;
    }

    let style = if bold { pill(color) } else { theme::text() };

    buf.set_string(right - label.len() as u16, seen.status, label, style);
}

#[cfg(test)]
#[path = "code_overlay_tests.rs"]
mod tests;
