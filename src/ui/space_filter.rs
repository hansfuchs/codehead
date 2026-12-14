//! The space filter row: ` space      all 7   ▪ work 4   ▪ personal 3`. 1 pick per session, shared
//! by the threads, agents and merge tabs, ctrl+p and the thread sidebar. ←→ (the owner's widget
//! routes them) step the pick; only shown with 1+ space.

use std::cell::RefCell;

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Widget;

use crate::domain::spaces::Space;
use crate::ui::theme;

/// The pick `any space`: the agents of 0 space (agents tab only).
pub(crate) const ANY: &str = "";

thread_local! {
    /// The session's pick, None: all. The UI runs on 1 thread: 1 value for every tab (a test's
    /// thread: its own value).
    static PICK: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// The session's pick (None: all).
pub(crate) fn pick() -> Option<String> {
    PICK.with(|pick| pick.borrow().clone())
}

pub(crate) fn set_pick(choice: Option<String>) {
    PICK.with(|pick| *pick.borrow_mut() = choice);
}

/// The pick as a row of SPACES sees it (ANY: the row has `any space`): a pick it lacks (a
/// deleted space, `any space` on the threads tab), or 0 spaces: all.
pub(crate) fn pick_in(spaces: &[Space], any: bool) -> Option<String> {
    pick().filter(|id| (any && id == ANY) || spaces.iter().any(|space| &space.id == id))
}

/// An item of SPACE passes PICK: all, its space, or `any space` for 0 space.
pub(crate) fn passes(pick: Option<&str>, space: Option<&str>) -> bool {
    match pick {
        None => true,
        Some(ANY) => space.is_none(),
        Some(id) => space == Some(id),
    }
}

/// The mark color of a space of color NAME (`sky`, `mauve`, `teal`, `peach`).
pub(crate) fn color(name: &str) -> Color {
    let palette = theme::pal();

    match name {
        "sky" => palette.sky,
        "mauve" => palette.mauve,
        "teal" => palette.teal,
        "peach" => palette.peach,
        _ => palette.accent,
    }
}

/// The mark color of space ID among SPACES.
pub(crate) fn color_of(spaces: &[Space], id: &str) -> Option<Color> {
    spaces
        .iter()
        .find(|space| space.id == id)
        .map(|space| color(&space.color))
}

/// 1 choice of the row.
pub(crate) struct Choice {
    /// None: all; `ANY`: any space; else the space id.
    pub(crate) id: Option<String>,
    pub(crate) label: String,
    pub(crate) color: Option<Color>,
}

/// The row's choices with their counts of the items' SPACES: all, each space, `any space` (ANY).
pub(crate) fn choices(spaces: &[Space], items: &[Option<&str>], any: bool) -> Vec<Choice> {
    let count = |pick: Option<&str>| items.iter().filter(|space| passes(pick, **space)).count();
    let mut choices = vec![Choice {
        id: None,
        label: format!("all {}", items.len()),
        color: None,
    }];

    for space in spaces {
        choices.push(Choice {
            id: Some(space.id.clone()),
            label: format!("{} {}", space.name, count(Some(&space.id))),
            color: Some(color(&space.color)),
        });
    }

    if any {
        choices.push(Choice {
            id: Some(ANY.into()),
            label: format!("any space {}", count(Some(ANY))),
            color: None,
        });
    }

    choices
}

/// The step of a ←→ key: → / `l` forward (1), else back (-1).
pub(crate) fn direction(key: KeyCode) -> isize {
    if matches!(key, KeyCode::Right | KeyCode::Char('l')) {
        1
    } else {
        -1
    }
}

/// ←→: DELTA steps the session's pick over CHOICES, wrapping.
pub(crate) fn step(choices: &[Choice], delta: isize) {
    if choices.is_empty() {
        return;
    }

    let current = pick();
    let at = choices.iter().position(|choice| choice.id == current).unwrap_or(0);
    let next = (at as isize + delta).rem_euclid(choices.len() as isize) as usize;

    set_pick(choices[next].id.clone());
}

/// The row's lead, as wide as the status row's `status ` so both rows' pills start in 1 column.
const LEAD: &str = "space  ";
/// The blank and the `‹` column a tab group puts between its lead and its 1st pill.
const GAP: &str = "   ";

/// The row on AREA's 1st line: the pick as a tab pill (FOCUSED: accent), a space's `▪` in its color.
pub(crate) fn draw(buf: &mut Buffer, area: Rect, choices: &[Choice], focused: bool) {
    if area.height == 0 || choices.is_empty() {
        return;
    }

    let current = pick();
    let at = choices.iter().position(|choice| choice.id == current).unwrap_or(0);
    let mut spans = vec![Span::styled(LEAD, theme::muted()), Span::raw(GAP)];

    for (i, choice) in choices.iter().enumerate() {
        spans.extend(choice_spans(&choice.label, choice.color, i == at, focused));
        spans.push(Span::raw(" "));
    }

    Line::from(spans).render(Rect { height: 1, ..area }, buf);
}

/// 1 choice ` ▪ label ` as a tab (PICKED, FOCUSED: the pill): the `▪` (COLOR: a space's) in the
/// space's color, the pill's own text color on the pill.
pub(crate) fn choice_spans(label: &str, color: Option<Color>, picked: bool, focused: bool) -> Vec<Span<'static>> {
    let style = theme::tab(picked, focused);
    let mut spans = vec![Span::styled(" ", style)];

    if let Some(color) = color {
        spans.push(Span::styled("▪ ", mark_style(style, color, picked && focused)));
    }

    spans.push(Span::styled(format!("{label} "), style));

    spans
}

/// The `▪` of a space of COLOR in a span of STYLE: on a PILL the pill's text color (a space color
/// on the accent bg reads as noise), else the space's color, plain: a chosen name's bold and
/// underline stay on the name.
pub(crate) fn mark_style(style: Style, color: Color, pill: bool) -> Style {
    if pill {
        style
    } else {
        style.fg(color).remove_modifier(Modifier::BOLD | Modifier::UNDERLINED)
    }
}

#[cfg(test)]
#[path = "space_filter_tests.rs"]
mod tests;
