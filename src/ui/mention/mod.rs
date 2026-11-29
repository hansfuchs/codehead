//! `@` in a prompt input: a dropdown of agent cards (0 border) above the `@` (below: 0 room above),
//! grouped by harness like every other screen, filtered as the name is typed. ↑↓ move, tab / enter
//! insert `@name `, esc closes it (until the `@` is gone). With `replaceable` agents (thread view):
//! ←→ switch add / replace. Replace opens a 2nd dropdown of the thread's agents: ↑↓ pick 1, enter
//! inserts `@name (replaces @old) ` and closes both, ← (or esc) goes back to add.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use crate::domain::agents::Agent;
use crate::ui::cards;
use crate::ui::dropdown;
use crate::ui::textarea::{Pos, TextArea};
use crate::ui::theme;

/// Rows of 1 card in the dropdown: the sprite (0 blank rows between cards).
const CARD_ROWS: u16 = crate::ui::sprites::HEIGHT as u16;

/// What a click hit.
#[derive(Clone, Debug, PartialEq)]
enum Hit {
    Card(String),
    Target(String),
}

#[derive(Default)]
pub(crate) struct Mention {
    /// Index of the current card in the filtered order (groups A→Z, agents A→Z).
    cursor: usize,
    /// 1st virtual row in view.
    offset: usize,
    /// esc on the dropdown of the `@` at this position: closed until that `@` is gone.
    closed: Option<Pos>,
    /// Rows of the last draw (mouse).
    rows: Vec<(Rect, Hit)>,
    /// Agents of the thread a pick can replace. Empty: add only.
    pub replaceable: Vec<String>,
    /// Replace mode: the cursor in the 2nd dropdown (the agents the current card can replace).
    replace: Option<usize>,
    /// The last pick: name + the agent it replaces (None: add).
    pub picked: Option<(String, Option<String>)>,
    /// ↑↓: the current agent's `@name` in the text (the typed query: the filter).
    preview: crate::ui::dropdown::Preview,
}

/// Text after `@new` for a replace pick: ` (replaces @old)`.
pub(crate) fn replaces_note(old: &str) -> String {
    format!(" (replaces @{old})")
}

/// TEXT without its `(replaces @name)` notes (each with the space before it).
pub(crate) fn strip_replaces(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;

    while let Some(i) = rest.find(" (replaces @") {
        let after = &rest[i + " (replaces @".len()..];
        let name_end = after
            .find(|character: char| !(character.is_alphanumeric() || matches!(character, '-' | '_' | '.')))
            .unwrap_or(after.len());

        if after[name_end..].starts_with(')') {
            out.push_str(&rest[..i]);
            rest = &after[name_end + 1..];
        } else {
            out.push_str(&rest[..=i]);
            rest = &rest[i + 1..];
        }
    }

    out.push_str(rest);
    out
}

/// Agents (indexes of AGENTS) whose name starts with Q (0 such: contains Q), in dropdown order:
/// by harness, A→Z.
fn visible(agents: &[Agent], query: &str) -> Vec<(String, Vec<usize>)> {
    let query = query.to_lowercase();
    let prefix = agents.iter().any(|agent| agent.name.to_lowercase().starts_with(&query));

    cards::groups(agents, |agent| {
        if prefix {
            agent.name.to_lowercase().starts_with(&query)
        } else {
            agent.name.to_lowercase().contains(&query)
        }
    })
}

fn order(groups: &[(String, Vec<usize>)]) -> Vec<usize> {
    groups.iter().flat_map(|(_, group)| group.iter().copied()).collect()
}

impl Mention {
    /// Agents NAME can replace (every agent of the thread but NAME).
    fn targets(&self, name: &str) -> Vec<String> {
        self.replaceable
            .iter()
            .filter(|target| *target != name)
            .cloned()
            .collect()
    }

    fn pick(&mut self, input: &mut TextArea, at: Pos, name: &str, old: Option<String>) {
        let text = match &old {
            Some(old) => format!("@{name}{} ", replaces_note(old)),
            None => format!("@{name} "),
        };

        input.replace_to_cursor(at, &text);
        self.picked = Some((name.to_string(), old));
        self.cursor = 0;
        self.offset = 0;
        self.replace = None;
    }

    /// The `@` of TA, and its esc state: a closed `@` that is gone opens again on the next `@`.
    fn sync(&mut self, input: &TextArea) {
        if self.closed.is_some() && input.mention().map(|found| found.0) != self.closed {
            self.closed = None;
        }
    }

    /// The `@` of TA + its query. A live preview in the text: the query typed before it filters.
    /// None: 0 `@`, or closed.
    fn query(&self, input: &TextArea) -> Option<(Pos, String)> {
        let (at, query) = input.mention()?;

        if self.closed == Some(at) {
            return None;
        }

        let query = match self.preview.typed(input) {
            Some((pos, typed)) if pos == at => typed.chars().skip(1).collect(),
            _ => query,
        };

        Some((at, query))
    }

    /// The open dropdown: `@` position + the matching agents (in order). None: closed.
    fn open(&self, input: &TextArea, agents: &[Agent]) -> Option<(Pos, Vec<usize>)> {
        let (at, query) = self.query(input)?;
        let shown = order(&visible(agents, &query));

        (!shown.is_empty()).then_some((at, shown))
    }

    pub(crate) fn is_open(&self, field: &TextArea, agents: &[Agent]) -> bool {
        self.open(field, agents).is_some()
    }

    /// Key for the dropdown. true: used (the input must not see it).
    pub(crate) fn key(&mut self, key: KeyEvent, input: &mut TextArea, agents: &[Agent]) -> bool {
        self.sync(input);

        let Some((at, shown)) = self.open(input, agents) else {
            self.cursor = 0;
            self.replace = None;
            return false;
        };

        let plain = key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT;
        let count = shown.len();

        self.cursor = self.cursor.min(count - 1);
        let name = agents[shown[self.cursor]].name.clone();
        let targets = self.targets(&name);

        if let Some(character) = self.replace {
            return replace_key(key, input, at, &name, &targets, character, self);
        }

        key_add(
            key,
            input,
            agents,
            self,
            MentionSelection {
                at,
                shown,
                plain,
                count,
                name,
                targets,
            },
        )
    }

    /// Row of the last draw at P (hover).
    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        self.rows.iter().map(|(rect, _)| *rect).find(|rect| rect.contains(at))
    }

    /// Click on a card: insert it (add); on an agent of the replace dropdown: replace it. true: used.
    pub(crate) fn mouse(&mut self, event: MouseEvent, input: &mut TextArea, agents: &[Agent]) -> bool {
        handle_click(self, event, input, agents)
    }
}

#[cfg(test)]
#[path = "mention_tests.rs"]
mod tests;

fn handle_click(mention: &mut Mention, event: MouseEvent, input: &mut TextArea, agents: &[Agent]) -> bool {
    let area = crate::ui::list_nav::rows_area(&mention.rows);

    // the wheel over the cards: ↑ / ↓ (the name in the text, as the keys do)
    if crate::ui::list_nav::is_wheel(event, area) {
        let count = mention.open(input, agents).map_or(0, |(_, shown)| shown.len());

        if let Some(key) = crate::ui::list_nav::wheel_key(event, area, mention.cursor, count) {
            mention.key(key, input, agents);
        }

        return true;
    }

    if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
        return false;
    }

    let at = Position {
        x: event.column,
        y: event.row,
    };

    let Some(hit) = mention
        .rows
        .iter()
        .find(|(rect, _)| rect.contains(at))
        .map(|(_, hit)| hit.clone())
    else {
        return false;
    };

    if let Some((pos, shown)) = mention.open(input, agents) {
        match hit {
            Hit::Card(name) => mention.pick(input, pos, &name, None),
            Hit::Target(old) => {
                let name = agents[shown[mention.cursor.min(shown.len() - 1)]].name.clone();

                mention.pick(input, pos, &name, Some(old));
            }
        }
    }

    true
}

fn key_add(
    key: KeyEvent,
    input: &mut TextArea,
    agents: &[Agent],
    mention: &mut Mention,
    settings: MentionSelection,
) -> bool {
    let MentionSelection {
        at,
        shown,
        plain,
        count,
        name,
        targets,
    } = settings;

    match key.code {
        KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown if plain => {
            mention.cursor = crate::ui::list_nav::key(
                &key,
                mention.cursor,
                count,
                crate::ui::dropdown::MAX_ROWS,
                crate::ui::list_nav::Keys::UnderInput,
            )
            .unwrap_or(mention.cursor);

            // the agent's `@name` in the text at once
            let typed = match mention.preview.typed(input) {
                Some((_, typed)) => typed,
                None => input.mention().map_or_default(|(_, query)| format!("@{query}")),
            };

            let name = agents[shown[mention.cursor]].name.clone();

            mention.preview.show(input, at, &typed, &format!("@{name}"));
        }
        KeyCode::Right if key.modifiers.is_empty() && !targets.is_empty() => mention.replace = Some(0),
        KeyCode::Left if key.modifiers.is_empty() && !targets.is_empty() => {}
        KeyCode::Tab | KeyCode::Enter if key.modifiers.is_empty() => mention.pick(input, at, &name, None),
        KeyCode::Esc if key.modifiers.is_empty() => {
            mention.closed = Some(at);
            mention.cursor = 0;
        }
        // a name char after a preview: the typed query again, the char after it
        KeyCode::Char(ch)
            if plain && (ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.')) && mention.preview.revert(input) =>
        {
            mention.cursor = 0;
            return false;
        }
        _ => {
            // typing goes on: the 1st match is current again
            if matches!(key.code, KeyCode::Char(_) | KeyCode::Backspace) {
                mention.cursor = 0;
            }

            return false;
        }
    }

    true
}

mod render;

struct MentionSelection {
    at: Pos,
    shown: Vec<usize>,
    plain: bool,
    count: usize,
    name: String,
    targets: Vec<String>,
}

fn replace_key(
    key: KeyEvent,
    input: &mut TextArea,
    at: Pos,
    name: &str,
    targets: &[String],
    target: usize,
    mention: &mut Mention,
) -> bool {
    let plain = key.modifiers.is_empty() || key.modifiers == KeyModifiers::SHIFT;
    let targets_len = targets.len().max(1);

    match key.code {
        KeyCode::Up if plain => mention.replace = Some((target + targets_len - 1) % targets_len),
        KeyCode::Down if plain => mention.replace = Some((target + 1) % targets_len),
        KeyCode::Left | KeyCode::Esc if key.modifiers.is_empty() => mention.replace = None,
        KeyCode::Right if key.modifiers.is_empty() => {}
        KeyCode::Tab | KeyCode::Enter if key.modifiers.is_empty() => {
            let old = targets.get(target.min(targets_len - 1)).cloned();

            mention.pick(input, at, name, old);
        }
        _ => {
            // typing goes on: back to add, the 1st match current again
            mention.replace = None;
            mention.cursor = 0;
            return false;
        }
    }

    true
}
