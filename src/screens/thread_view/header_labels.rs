use super::{Card, HEADER_H, MAX_HEADER_H};
use crate::ui::keys::SEND_KEY;

/// Agents box of CARDS: left border + 1 space, the cards, 2 spaces + right border (the last card's
/// 4 gap columns hold 3 of those). 0 cards: 0.
pub(super) fn cards_w(cards: &[Card]) -> u16 {
    if cards.is_empty() {
        0
    } else {
        cards.iter().map(|card| card.width).sum::<u16>() + 1
    }
}

/// Header rows (inside its frame + its top border) for COUNT agents on HARNESSES harnesses.
pub(super) fn header_rows(harnesses: usize, count: usize) -> u16 {
    // tokens box: 1 row per harness (its plan windows), 1 per agent (its context)
    (crate::features::cost::box_rows(harnesses, count) + 1).clamp(HEADER_H, MAX_HEADER_H)
}

/// Width of the input in its bubble: `│ ` left, ` │` right.
pub(super) fn input_width(cols: u16) -> u16 {
    cols.saturating_sub(4)
}

/// WORD with its 1st letter upper case: `claude` → `Claude`.
pub(super) fn title_case(word: &str) -> String {
    let mut chars = word.chars();

    chars
        .next()
        .map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

/// Effort level as the header shows it: `medium` → `Medium`, `xhigh` → `XHigh`.
pub(super) fn effort_label(level: &str) -> String {
    if level == "xhigh" {
        "XHigh".into()
    } else {
        title_case(level)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PromptHint {
    Directory,
    History,
    Shell,
    Empty,
    Text,
}

/// The prompt's keys in MODE, as a hint line: the quick modal lists them.
pub(super) fn hint_keys(mode: PromptHint) -> String {
    let keys = match mode {
        PromptHint::Directory => "enter: cd · esc / ↑: back",
        PromptHint::History => "↑↓ ctrl+r: pick · enter: take · esc: close · type: filter",
        PromptHint::Shell => {
            "enter: run · →: suggestion · ↑↓: history · ctrl+r: search · ↓: dir · output: to the agents with your next message"
        }
        PromptHint::Empty => return format!("{SEND_KEY}: send · !: shell mode · ↑↓: history"),
        PromptHint::Text => return format!("{SEND_KEY}: send · ↑↓: history"),
    };

    keys.into()
}
