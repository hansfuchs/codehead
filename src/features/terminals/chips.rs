//! What the top bar says about the panes at the right: the chat, the terminals, a failure.

use super::Place;
use crate::domain::palette::pal;
use crate::domain::terminals;
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

/// Up to this width the bar has room for the count alone.
const NARROW: u16 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chip {
    Chat,
    Terminals,
    Failed,
}

/// The chips of 1 bar: their texts, then where they were drawn.
#[derive(Default)]
pub(crate) struct Chips {
    parts: Vec<(Chip, String, Style)>,
    areas: Vec<(Rect, Chip)>,
}

/// PLACE's chips on a bar WIDTH wide; CHAT: its name and if it shows, None on the other tabs.
pub(crate) fn chips(place: &Place, chat: Option<(&str, bool)>, open: bool, width: u16) -> Chips {
    // no worktree yet: the terminals of the checkout it comes from are not this thread's
    let (count, running, missed) = if place.pending {
        (0, 0, None)
    } else {
        terminals::with(place.dir, |all| {
            (all.all.len(), all.running(), all.missed().map(|(_, count)| count))
        })
    };

    let style = |shown: bool| if shown { theme::accent_bold() } else { theme::muted() };
    let mut parts = Vec::new();

    if let Some((name, shown)) = chat.filter(|_| width > NARROW) {
        parts.push((Chip::Chat, format!(" > {name} "), style(shown)));
    }

    let name = match (count, width > NARROW) {
        (0, _) => " > terminals".to_string(),
        (_, true) => format!(" > terminals {count}"),
        (_, false) => format!(" > {count}"),
    };

    parts.push((Chip::Terminals, name, style(open)));

    if let Some(failed) = missed {
        let red = theme::fg(pal().error()).add_modifier(Modifier::BOLD);

        parts.push((Chip::Failed, format!(" ✕ {failed} failed"), red));
    } else if running > 0 && !open {
        parts.push((Chip::Terminals, format!(" · {running} running"), theme::muted()));
    }

    Chips {
        parts,
        areas: Vec::new(),
    }
}

impl Chips {
    /// With 1 free column at the end.
    pub(crate) fn width(&self) -> u16 {
        self.parts.iter().map(|(_, text, _)| text.width() as u16).sum::<u16>() + 1
    }

    /// Draws them so that they end at RIGHT.
    pub(crate) fn draw(&mut self, buf: &mut Buffer, right: u16, y: u16) {
        let mut x = right.saturating_sub(self.width());

        for (chip, text, style) in &self.parts {
            let (end, _) = buf.set_stringn(x, y, text, usize::from(right.saturating_sub(x)), *style);

            self.areas.push((Rect::new(x, y, end - x, 1), *chip));
            x = end;
        }
    }

    pub(crate) fn at(&self, at: Position) -> Option<Chip> {
        self.areas
            .iter()
            .find(|(area, _)| area.contains(at))
            .map(|(_, chip)| *chip)
    }
}
