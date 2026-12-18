//! Chains in the list (`domain::lineage`): 1 card per chain, its newest thread on top with
//! `N threads` right on its status row. → unfolds the chain's other threads below it (a line in the
//! left gutter, 1 glyph per relation: `┣━` handoff, `┣╍` branch), ← folds it.

use std::collections::{HashMap, HashSet};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::{Paragraph, Widget};

use super::{Card, ThreadList};
use crate::domain::lineage::BRANCH;
use crate::ui::theme;

/// Columns of the gutter left of an unfolded chain's threads.
pub(super) const GUTTER: u16 = 3;

/// A row's place in its chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place {
    /// The chain's top card: COUNT threads (1: a lone thread), unfolded or not.
    Head { count: usize, open: bool },
    /// An unfolded chain's other thread: how it came, the chain's last row.
    Member { came: Came, last: bool },
}

/// How a chain's thread came: the chain's 1st thread, `> handoff`, `> branch`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Came {
    Start,
    Handoff,
    Branch,
}

impl Place {
    /// Columns left of a 1-row card.
    pub(super) fn indent(self) -> u16 {
        match self {
            Place::Head { .. } => 0,
            Place::Member { .. } => GUTTER,
        }
    }
}

impl Came {
    fn of(card: &Card) -> Came {
        match card.lineage.relation.as_deref() {
            None => Came::Start,
            Some(BRANCH) => Came::Branch,
            Some(_) => Came::Handoff,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Came::Start => "start",
            Came::Handoff => "handoff",
            Came::Branch => "branch",
        }
    }
}

impl ThreadList {
    /// The threads of chain CHAIN (root id) only, unfolded, every status (the thread view's
    /// chain label).
    pub(crate) fn show_chain(&mut self, chain: &str) {
        self.filter.set_text(&format!("chain:{chain}"));
        self.unfolded.insert(chain.to_string());
        self.stat_pick = Some(super::StatusTab::All);
        self.cursor = 0;
        self.offset = 0;
    }

    /// The place of the row under the cursor.
    pub(super) fn place(&self) -> Option<Place> {
        self.rows().get(self.cursor).map(|(_, place)| *place)
    }

    /// → on a folded chain: its threads below it. False: 0 chain to unfold.
    pub(super) fn unfold(&mut self) -> bool {
        let Some(Place::Head { count, open: false }) = self.place() else {
            return false;
        };
        if count < 2 {
            return false;
        }

        let Some(card) = self.current() else {
            return false;
        };

        self.unfolded.insert(card.chain().to_string());
        true
    }

    /// ← in an unfolded chain: folded, the cursor on its top card. False: 0 chain to fold.
    pub(super) fn fold(&mut self) -> bool {
        let (Some(Place::Head { open: true, .. } | Place::Member { .. }), Some(card)) = (self.place(), self.current())
        else {
            return false;
        };

        let chain = card.chain().to_string();

        self.unfolded.remove(&chain);

        if let Some(row) = self.visible().iter().position(|&i| self.cards[i].chain() == chain) {
            self.cursor = row;
        }

        true
    }
}

/// ROWS (card indices, in order) with 1 row per chain: the chain's first row, then (unfolded,
/// OPEN) the chain's other threads of BASE in BASE's order.
pub(super) fn fold_rows(
    cards: &[Card],
    rows: Vec<usize>,
    base: &[usize],
    open: &HashSet<String>,
) -> Vec<(usize, Place)> {
    let mut by_chain: HashMap<&str, Vec<usize>> = HashMap::new();

    for &i in base {
        by_chain.entry(cards[i].chain()).or_default().push(i);
    }

    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(rows.len());

    for i in rows {
        let chain = cards[i].chain();
        if !seen.insert(chain) {
            continue;
        }

        let others: Vec<usize> = by_chain
            .get(chain)
            .into_iter()
            .flatten()
            .copied()
            .filter(|&j| j != i)
            .collect();
        let unfolded = open.contains(chain) && !others.is_empty();

        out.push((
            i,
            Place::Head {
                count: others.len() + 1,
                open: unfolded,
            },
        ));

        if unfolded {
            out.extend(members(cards, &others));
        }
    }

    out
}

fn members(cards: &[Card], others: &[usize]) -> Vec<(usize, Place)> {
    let last = others.len().saturating_sub(1);

    others
        .iter()
        .enumerate()
        .map(|(row, &i)| {
            (
                i,
                Place::Member {
                    came: Came::of(&cards[i]),
                    last: row == last,
                },
            )
        })
        .collect()
}

/// The marks of PLACE on the card at RECT: the count tag of a chain's top card (status row),
/// the relation (its rule) and the gutter line of an unfolded chain's thread.
/// How the thread at PLACE came into its unfolded chain (a tag of its card); a head: None.
pub(super) fn came_tag(place: Place) -> Option<&'static str> {
    match place {
        Place::Member { came, .. } => Some(came.label()),
        Place::Head { .. } => None,
    }
}

/// The chain marks of the card in RECT: a head's `N threads` right on its status row (the row
/// above its tags line, if TAGGED), a member's gutter.
pub(super) fn draw_place(buf: &mut Buffer, rect: Rect, place: Place, tagged: bool) {
    match place {
        Place::Head { count, open } if count > 1 => {
            let tag = format!(" {count} threads {} ", if open { "←" } else { "→" });

            let width = tag.chars().count() as u16;

            draw_tag(
                buf,
                rect.right().saturating_sub(width + 2),
                rect.bottom().saturating_sub(1 + u16::from(tagged)),
                rect.right(),
                &tag,
            );
        }
        Place::Member { came, last } => {
            draw_gutter(buf, rect, came == Came::Branch, last);
        }
        Place::Head { .. } => {}
    }
}

fn draw_tag(buf: &mut Buffer, x: u16, y: u16, right: u16, tag: &str) {
    let width = tag.chars().count() as u16;
    if x + width + 2 > right {
        return;
    }

    Paragraph::new(Span::styled(tag.to_string(), theme::muted())).render(Rect { x, y, width, height: 1 }, buf);
}

/// `┃` down the gutter, `┣━` (`┗━` last; `╍` a branch) at the card's title row.
fn draw_gutter(buf: &mut Buffer, rect: Rect, branch: bool, last: bool) {
    let Some(x) = rect.x.checked_sub(GUTTER - 1) else {
        return;
    };

    let line = if branch { "╍" } else { "━" };

    for y in rect.y..rect.bottom() {
        let glyph = match y - rect.y {
            0 => "┃".to_string(),
            1 => format!("{}{line}", if last { "┗" } else { "┣" }),
            _ if last => continue,
            _ => "┃".to_string(),
        };

        buf.set_string(x, y, glyph, theme::line());
    }
}

#[cfg(test)]
#[path = "thread_list_chains_tests.rs"]
mod tests;
