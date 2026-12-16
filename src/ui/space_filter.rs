//! The space filter row: ` space      all 7   ▪ work 4   ▪ personal 3`. 1 pick per session, shared
//! by the threads, agents and merge tabs and the thread sidebar. ←→ (the owner's widget
//! routes them) step the pick; only shown with 1+ space.

use std::cell::RefCell;

use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Widget;
use unicode_width::UnicodeWidthStr;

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
/// deleted space, `any space` on the threads sidebar), or 0 spaces: all.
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
/// [`GAP`] with pills out of view at the left.
const GAP_MORE: &str = " ‹ ";

/// The pills of the last draw, for clicks.
#[derive(Default)]
pub(crate) struct Pills(Vec<(Rect, Option<String>)>);

impl Pills {
    /// A click at AT on a pill: it is the session's pick. True: a pill was hit.
    pub(crate) fn click(&self, at: Position) -> bool {
        let Some((_, id)) = self.0.iter().find(|(rect, _)| rect.contains(at)) else {
            return false;
        };

        set_pick(id.clone());

        true
    }
}

/// The row on AREA's 1st line: the pick as a tab pill (FOCUSED: accent), a space's `▪` in its color.
pub(crate) fn draw(buf: &mut Buffer, area: Rect, choices: &[Choice], focused: bool) -> Pills {
    if area.height == 0 || choices.is_empty() {
        return Pills::default();
    }

    let row = Rect { height: 1, ..area };

    let current = pick();
    let at = choices.iter().position(|choice| choice.id == current).unwrap_or(0);
    let mut x = row.x + (LEAD.len() + GAP.len()) as u16;
    let shown = window(choices, at, row.right().saturating_sub(x));
    let before = if shown.start > 0 { GAP_MORE } else { GAP };
    let mut spans = vec![Span::styled(LEAD, theme::muted()), Span::styled(before, theme::muted())];
    let mut pills = Vec::new();

    for (i, choice) in choices.iter().enumerate().take(shown.end).skip(shown.start) {
        let width = pill_width(choice);

        pills.push((Rect { x, width, ..row }.intersection(row), choice.id.clone()));
        x += width + 1;
        spans.extend(choice_spans(&choice.label, choice.color, i == at, focused));
        spans.push(Span::raw(" "));
    }

    // a click on `‹` `›`: the next pill out of view on that side
    if shown.start > 0 {
        let more = Rect {
            x: row.x + LEAD.len() as u16,
            width: GAP.len() as u16,
            ..row
        };

        pills.push((more, choices[shown.start - 1].id.clone()));
    }

    if shown.end < choices.len() {
        spans.push(Span::styled("›", theme::muted()));
        pills.push((
            Rect { x, width: 1, ..row }.intersection(row),
            choices[shown.end].id.clone(),
        ));
    }

    Line::from(spans).render(row, buf);

    Pills(pills)
}

fn pill_width(choice: &Choice) -> u16 {
    let mark = if choice.color.is_some() { 2 } else { 0 };

    (choice.label.width() + mark + 2) as u16
}

/// The choices in view in ROOM columns: the picked one (AT) always, 2 columns stay for the `›`.
fn window(choices: &[Choice], at: usize, room: u16) -> std::ops::Range<usize> {
    let fits = |start: usize, end: usize| {
        let taken: u16 = choices[start..end].iter().map(|choice| pill_width(choice) + 1).sum();
        let more = if end < choices.len() { 2 } else { 0 };

        taken + more <= room + 1
    };

    let start = (0..at).find(|&start| fits(start, at + 1)).unwrap_or(at);
    let end = (at + 1..=choices.len())
        .rev()
        .find(|&end| fits(start, end))
        .unwrap_or(at + 1);

    start..end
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
