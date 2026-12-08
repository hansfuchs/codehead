//! The views of 1 PR, 1 row of tabs under its checks: comments (the 1st), description, changes.

use super::{Frame, Line, Paragraph, Rect, Span, Style, UnicodeWidthStr, theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Sub {
    #[default]
    Comments,
    Description,
    Changes,
}

impl Sub {
    const ALL: [Sub; 3] = [Sub::Comments, Sub::Description, Sub::Changes];

    /// DELTA views on (the 1st and the last: stay). WIDE: 2 views, the overview and the changes.
    pub(super) fn step(self, delta: isize, wide: bool) -> Sub {
        if wide {
            return match (delta > 0, self) {
                (true, _) => Sub::Changes,
                (false, Sub::Changes) => Sub::Comments,
                (false, view) => view,
            };
        }

        let at = Sub::ALL.iter().position(|view| *view == self).unwrap_or(0) as isize;

        Sub::ALL[(at + delta).clamp(0, Sub::ALL.len() as isize - 1) as usize]
    }
}

/// The views row: its line (SUB picked; FOCUSED: the row has the keys), each tab's (x, width).
/// WIDE: the comments and the description show side by side, as 1 view.
pub(super) fn view_tabs(sub: Sub, comments: usize, focused: bool, wide: bool) -> (Line<'static>, Vec<(u16, u16, Sub)>) {
    let changes = (Sub::Changes, " changes ".to_string());

    let labels = if wide {
        vec![(Sub::Comments, " overview ".to_string()), changes]
    } else {
        vec![
            (Sub::Comments, format!(" comments {comments} ")),
            (Sub::Description, " description ".to_string()),
            changes,
        ]
    };

    let mut spans = Vec::new();
    let mut cells = Vec::new();
    let mut x = 0;

    for (view, label) in labels {
        let width = label.width() as u16;

        cells.push((x, width, view));
        let picked = view == sub || (wide && view == Sub::Comments && sub != Sub::Changes);

        spans.push(Span::styled(label, theme::tab(picked, focused)));
        spans.push(Span::raw(" "));
        x += width + 1;
    }

    spans.push(Span::styled(" < >: view", theme::muted()));

    (Line::from(spans), cells)
}

/// An input's box in AREA, as the prompt of the chat: a title row (TITLE in STYLE), 0 border.
/// Returns the room of its text; `fill_input_box` after the text is drawn.
pub(super) fn input_box(frame: &mut Frame, area: Rect, title: &str, style: Style) -> Rect {
    frame.render_widget(
        Paragraph::new(Span::styled(title.to_string(), style)).style(theme::panel()),
        Rect { height: 1, ..area },
    );

    Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(2),
    }
}
