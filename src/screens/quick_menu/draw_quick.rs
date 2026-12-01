//! The quick tab's list: per section a heading and its commands. More lines than the body
//! holds: the list follows the cursor, a `↑ n more` / `↓ n more` line at each cut edge.

use super::{Frame, Item, Line, Menu, Modifier, Paragraph, Rect, Span, Style, theme, thread_card};

/// 1 line of the list.
#[derive(Clone, Copy)]
enum Row<'item> {
    Gap,
    Heading(&'static str),
    Command(usize, &'item Item),
}

impl Menu {
    pub(super) fn draw_quick(&mut self, frame: &mut Frame, body: Rect) {
        let rows = rows(&self.items);
        let height = usize::from(body.height);
        let cursor_row = rows
            .iter()
            .position(|row| matches!(row, Row::Command(i, _) if *i == self.qcursor))
            .unwrap_or(0);

        self.qoffset = offset(self.qoffset, cursor_row, rows.len(), height);
        let end = (self.qoffset + height).min(rows.len());

        let look = Look {
            cursor: self.qcursor,
            key_width: self
                .items
                .iter()
                .map(|item| item.key.chars().count())
                .max()
                .unwrap_or(0),
        };

        for (at, row) in rows[self.qoffset..end].iter().enumerate() {
            let area = Rect {
                y: body.y + at as u16,
                height: 1,
                ..body
            };

            match cut_edge(&rows, self.qoffset, self.qoffset + at, height) {
                Some((arrow, count)) => draw_more(frame, area, arrow, count),
                None => self
                    .layout
                    .rows
                    .extend(draw_row(frame, area, *row, &look).map(|i| (area, i))),
            }
        }
    }
}

/// Line AT of ROWS on a cut edge of the view (its 1st line: FIRST): the arrow to the commands
/// out of view on that side, their count.
fn cut_edge(rows: &[Row<'_>], first: usize, at: usize, height: usize) -> Option<(char, usize)> {
    let last = first + height - 1;

    if at == first && first > 0 {
        return Some(('↑', commands(&rows[..=first])));
    }

    if at == last && last + 1 < rows.len() {
        return Some(('↓', commands(&rows[last..])));
    }

    None
}

struct Look {
    cursor: usize,
    key_width: usize,
}

/// Per section: a blank line (after the 1st), its heading, its commands.
fn rows(items: &[Item]) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    let mut last: Option<&str> = None;

    for (i, item) in items.iter().enumerate() {
        let new = last != Some(item.section);

        if new && last.is_some() {
            rows.push(Row::Gap);
        }

        if new {
            rows.push(Row::Heading(item.section));
        }

        last = Some(item.section);

        rows.push(Row::Command(i, item));
    }

    rows
}

fn commands(rows: &[Row<'_>]) -> usize {
    rows.iter().filter(|row| matches!(row, Row::Command(..))).count()
}

/// The 1st line in view: WAS, moved so that line CURSOR shows (1 line off a cut edge: that
/// edge holds the `more` line).
fn offset(was: usize, cursor: usize, count: usize, height: usize) -> usize {
    if count <= height {
        return 0;
    }

    let margin = usize::from(height > 2);
    let mut first = was.min(count - height);

    if cursor < first + margin {
        first = cursor.saturating_sub(margin);
    }

    if cursor + margin >= first + height {
        first = cursor + margin + 1 - height;
    }

    first.min(count - height)
}

fn draw_more(frame: &mut Frame, area: Rect, arrow: char, count: usize) {
    frame.render_widget(
        Paragraph::new(Span::styled(format!("   {arrow} {count} more"), theme::muted())),
        area,
    );
}

/// Draws ROW in AREA. A command: its index (a click runs it).
fn draw_row(frame: &mut Frame, area: Rect, row: Row<'_>, look: &Look) -> Option<usize> {
    let (i, item) = match row {
        Row::Gap => return None,
        Row::Heading(section) => {
            frame.render_widget(
                Paragraph::new(Span::styled(section, theme::muted().add_modifier(Modifier::BOLD))),
                area,
            );
            return None;
        }
        Row::Command(i, item) => (i, item),
    };

    let key_width = look.key_width;
    let highlighted = i == look.cursor;
    let (key_style, label_style) = Menu::row_style(highlighted);
    let label = thread_card::fit(&item.label, (area.width as usize).saturating_sub(key_width + 4));
    let line = Line::from(vec![
        Span::styled(format!(" {:<key_width$}  ", item.key), key_style),
        Span::styled(label, label_style),
    ]);

    frame.render_widget(
        Paragraph::new(line).style(if highlighted { theme::pill() } else { Style::default() }),
        area,
    );

    Some(i)
}
