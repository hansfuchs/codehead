//! The views of 1 PR, 1 row of tabs under its checks: comments (the 1st), description, changes.

use super::{Line, Span, UnicodeWidthStr, theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Sub {
    #[default]
    Comments,
    Description,
    Changes,
}

impl Sub {
    const ALL: [Sub; 3] = [Sub::Comments, Sub::Description, Sub::Changes];

    /// DELTA views on (the 1st and the last: stay).
    pub(super) fn step(self, delta: isize) -> Sub {
        let at = Sub::ALL.iter().position(|view| *view == self).unwrap_or(0) as isize;

        Sub::ALL[(at + delta).clamp(0, Sub::ALL.len() as isize - 1) as usize]
    }
}

/// The views row: its line (SUB picked; FOCUSED: the row has the keys), each tab's (x, width).
pub(super) fn view_tabs(sub: Sub, comments: usize, focused: bool) -> (Line<'static>, Vec<(u16, u16, Sub)>) {
    let labels = [
        (Sub::Comments, format!(" comments {comments} ")),
        (Sub::Description, " description ".to_string()),
        (Sub::Changes, " changes ".to_string()),
    ];
    let mut spans = Vec::new();
    let mut cells = Vec::new();
    let mut x = 0;

    for (view, label) in labels {
        let width = label.width() as u16;

        cells.push((x, width, view));
        spans.push(Span::styled(label, theme::tab(view == sub, focused)));
        spans.push(Span::raw(" "));
        x += width + 1;
    }

    spans.push(Span::styled(" < >: view", theme::muted()));

    (Line::from(spans), cells)
}
