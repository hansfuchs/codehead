//! Where a thread on the diff sits: its file and line, the diff's rows above it.

use super::conversation::{PANEL_PAD, Panel};
use super::{Line, OverviewRows, Span, Stop, UnicodeWidthStr, theme};

/// The rows of the diff a thread shows above its 1st comment (GitHub: 4).
const HUNK_ROWS: usize = 4;

/// The `path:line` of the thread, on its own row: the head row has 0 room for a long path. Cut
/// from the left: the file's name and the line stay.
pub(super) fn append_place(overview: &mut OverviewRows<'_>, panel: &Panel) {
    let Some(place) = panel.on_line.as_ref() else {
        return;
    };

    let room = panel.width.saturating_sub(PANEL_PAD);
    let line = Line::from(vec![
        panel.edge.clone(),
        Span::styled(tail(place, room), theme::muted()),
    ]);

    overview.rows.push(panel.row(line, Stop::Comment(panel.index, 0)));
}

/// The last rows of the diff the thread is on: what the 1st comment talks about.
pub(super) fn append_hunk(overview: &mut OverviewRows<'_>, panel: &Panel) {
    let rows: Vec<&str> = panel.hunk.lines().filter(|row| !row.starts_with("@@")).collect();
    let room = panel.width.saturating_sub(PANEL_PAD);

    for row in &rows[rows.len().saturating_sub(HUNK_ROWS)..] {
        let style = match row.chars().next() {
            Some('+') => theme::fg(theme::pal().success()),
            Some('-') => theme::fg(theme::pal().error()),
            _ => theme::muted(),
        };

        let text = crate::ui::thread_card::fit(&row.replace('\t', "    "), room);
        let line = Line::from(vec![panel.edge.clone(), Span::styled(text, style)]);

        overview.rows.push(panel.row(line, Stop::Comment(panel.index, 0)));
    }
}

/// TEXT in ROOM columns: its end, `…` for the start that is cut.
fn tail(text: &str, room: usize) -> String {
    if text.width() <= room {
        return text.to_string();
    }

    let mut kept: Vec<char> = Vec::new();
    let mut width = 1;

    for character in text.chars().rev() {
        width += unicode_width::UnicodeWidthChar::width(character).unwrap_or(0);

        if width > room {
            break;
        }

        kept.push(character);
    }

    format!("…{}", kept.into_iter().rev().collect::<String>())
}
