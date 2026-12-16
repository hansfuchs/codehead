//! The sidebar of a view (the chat's threads + agents, the merge tab's PR list, the files
//! list): 1 width for all of them, so the content right of it starts at the same column.

use std::cell::Cell;

/// Columns of a sidebar at most (the empty column right of it not incl.).
pub(crate) const WIDTH: u16 = 60;
/// Columns of a sidebar at least: room for a thread card and the tokens box.
const MIN_WIDTH: u16 = 48;

/// Columns of a sidebar on a screen of SCREEN columns: the threads sidebar and the files list
/// take the same, on every tab.
pub(crate) fn width(screen: u16) -> u16 {
    (screen / 4).clamp(MIN_WIDTH, WIDTH)
}

/// Why AREA has 0 room for the threads (COLUMNS × ROWS at least); None: it has.
pub(crate) fn no_room(area: ratatui::layout::Rect, columns: u16, rows: u16) -> Option<String> {
    if area.width < columns {
        return Some(format!(
            "the threads need {columns} columns · this window: {}",
            area.width
        ));
    }

    (area.height < rows).then(|| format!("the threads need {rows} rows · this window: {}", area.height))
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Shown,
    Hidden,
    /// Hidden by the owner, on screen while its list has the keys.
    Peek,
}

// the sidebar's key and the quick menu hide and show it (every screen), for the whole session.
// thread-local: the UI runs on 1 thread; parallel tests keep their own state
thread_local! {
    static STATE: Cell<State> = const { Cell::new(State::Shown) };
}

pub(crate) fn hidden() -> bool {
    STATE.get() == State::Hidden
}

/// Off every screen until `show` (or a `peek`).
pub(crate) fn hide() {
    STATE.set(State::Hidden);
}

/// Back on every screen for good.
pub(crate) fn show() {
    STATE.set(State::Shown);
}

/// A hidden sidebar on screen until its list loses the keys (`settle`).
pub(crate) fn peek() {
    if hidden() {
        STATE.set(State::Peek);
    }
}

/// Before a draw: a peek ends once the sidebar has 0 KEYS.
pub(crate) fn settle(keys: bool) {
    if STATE.get() == State::Peek && !keys {
        STATE.set(State::Hidden);
    }
}

/// The quick menu's row for the sidebar, ON SCREEN or not.
pub(crate) fn toggle_label(on_screen: bool) -> &'static str {
    if on_screen {
        "threads sidebar: hide"
    } else {
        "threads sidebar: show"
    }
}

/// ` TITLE` on the 1st row of AREA, a solid band (0 rule). KEYS: the block below has the keys
/// (accent).
pub(crate) fn title(frame: &mut ratatui::Frame, area: ratatui::layout::Rect, title: &str, keys: bool) {
    use crate::ui::theme;
    use ratatui::text::{Line, Span};

    let style = if keys { theme::accent_bold() } else { theme::muted() };

    frame.render_widget(
        ratatui::widgets::Paragraph::new(Line::from(Span::styled(format!(" {title}"), style))).style(theme::panel()),
        ratatui::layout::Rect { height: 1, ..area },
    );
}
