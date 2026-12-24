use crate::features::chat::{
    Attachment, Drawn, Line, Row, Span, Style, UnicodeWidthStr, attachments, clip_row, clock, link_markers, memo, theme,
};
use crate::ui::padding;

/// The owner's message: a bubble on the right, solid hover bg, the time on its left. LAST: who spoke before it.
pub(super) fn draw(drawn: &mut Drawn, width: usize, to: &[String], last: Option<&str>, text: &str, ts: u64) {
    let to_note = owner_to_note(to, last);
    let bg = Style::default().bg(theme::pal().surface1);
    let rows = owner_message_rows(width, text);
    let inner = rows.iter().map(|row| padding::width(&row.line)).max().unwrap_or(0);
    let box_w = inner + 4;
    let left = width.saturating_sub(box_w);
    let stamp = format!("{}{to_note} ", clock(ts));

    for (i, row) in rows.into_iter().enumerate() {
        let pad = inner - padding::width(&row.line);

        // left of the box: the time on the 1st row
        let time = if i == 0 && stamp.width() < left {
            stamp.clone()
        } else {
            String::new()
        };

        let mut spans = vec![
            Span::raw(padding::spaces(left - time.width())),
            Span::styled(time, theme::muted()),
        ];

        spans.push(Span::styled("  ", bg));
        spans.extend(row.line.spans);
        spans.push(Span::styled(padding::spaces(pad + 2), bg));
        let shift = (left + 2) as u16;

        let copies = row
            .copies
            .into_iter()
            .map(|(start, end, text)| (start + shift, end + shift, text))
            .collect();

        drawn.rows.push(Row {
            wrap: row.wrap,
            line: Line::from(spans),
            links: row
                .links
                .into_iter()
                .map(|(start, end, link)| (start + shift, end + shift, link))
                .collect(),
            copies,
            fold: row.fold,
            frame: row.frame,
        });
    }
}

/// The recipients of an owner message: only when more than 1, or not the agent of the message above.
fn owner_to_note(to: &[String], last_agent: Option<&str>) -> String {
    if to.len() > 1 || last_agent != to.first().map(String::as_str) {
        format!(" → {}", to.join(", "))
    } else {
        String::new()
    }
}

fn shade_row(row: &mut Row) {
    for span in &mut row.line.spans {
        if span.style.bg.is_none() {
            span.style = span.style.bg(theme::pal().surface1);
        }
    }
}

fn owner_message_rows(width: usize, text: &str) -> Vec<Row> {
    let (body, files) = attachments(text);
    let bubble_width = (width * 3 / 4).max(20).min(width);

    // markdown as the agents' text (bold, lists, code); the hover bg under every span
    let mut rows = memo::markdown(body.trim_end(), bubble_width.saturating_sub(4), &[]);

    link_markers(&mut rows, &files);

    for row in &mut rows {
        shade_row(row);
    }

    let clip = |file: &Attachment| {
        file.marker
            .as_ref()
            .map_or_else(|| file.path.clone(), |marker| format!("{marker} {}", file.path))
    };

    rows.extend(
        files
            .iter()
            .map(|file| clip_row(file, &clip(file), theme::muted().bg(theme::pal().surface1), 0)),
    );

    rows
}
