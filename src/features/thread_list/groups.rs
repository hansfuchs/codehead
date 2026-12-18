//! The groups of the active view: who needs the owner comes first, then who works, then the rest.
//! Each group's heading is on the empty row above its 1st card.

use super::chains::Place;
use super::{Card, Span, ThreadList, theme};
use crate::domain::thread_need::Need;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    Needs,
    Working,
    Rest,
    Stale,
    Shipped,
}

impl Group {
    fn of(card: &Card) -> Group {
        // first: the next-thread key goes to every thread of this group, a stale one too
        if card.need().is_some() {
            return Group::Needs;
        }

        match ThreadList::section(card) {
            1 => Group::Stale,
            2 => Group::Shipped,
            _ if card.agents.busy => Group::Working,
            _ => Group::Rest,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Group::Needs => "needs you",
            Group::Working => "working",
            Group::Rest => "rest",
            Group::Stale => "stale",
            Group::Shipped => "shipped",
        }
    }
}

/// The order of CARD in the active view; the cards of 1 rank keep the order they have.
pub(super) fn rank(card: &Card) -> (Group, Option<Need>) {
    let group = Group::of(card);

    (group, card.need().filter(|_| group == Group::Needs))
}

/// The heading above a group's 1st card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Heading {
    group: Group,
    count: usize,
}

impl Heading {
    pub(super) fn spans(self) -> Vec<Span<'static>> {
        let text = format!("{} · {}", self.group.label(), self.count);

        if self.group != Group::Needs {
            return vec![Span::styled(text, theme::muted())];
        }

        vec![
            Span::styled(text, theme::fg(theme::pal().attention())),
            Span::styled(
                format!("   {}: next", crate::infra::config::next_key().label),
                theme::muted(),
            ),
        ]
    }
}

impl ThreadList {
    /// The headings of ROWS; a list its groups do not order has none.
    pub(super) fn headings(&self, rows: &[(usize, Place)]) -> Vec<Option<Heading>> {
        if self.grouped() {
            headings(&self.cards, rows)
        } else {
            vec![None; rows.len()]
        }
    }
}

/// The heading of each of ROWS (None: not a group's 1st row), all None with 1 group: 0 to tell
/// apart. An unfolded chain's threads stay in the group of its top card.
fn headings(cards: &[Card], rows: &[(usize, Place)]) -> Vec<Option<Heading>> {
    let mut headings: Vec<Option<Heading>> = vec![None; rows.len()];
    let mut first = 0;

    for (row, (i, _)) in rows
        .iter()
        .enumerate()
        .filter(|(_, (_, place))| matches!(place, Place::Head { .. }))
    {
        let group = Group::of(&cards[*i]);

        match headings.get_mut(first).and_then(Option::as_mut) {
            Some(heading) if heading.group == group => heading.count += 1,
            _ => {
                first = row;
                headings[row] = Some(Heading { group, count: 1 });
            }
        }
    }

    if first == 0 { vec![None; rows.len()] } else { headings }
}
