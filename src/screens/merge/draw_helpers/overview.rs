use super::super::overview::MAX_WIDTH;
use super::{Block, Borders, Edit, Frame, Line, Merge, Paragraph, Rect, Span, Stop, theme};

pub(super) fn draw_overview(merge: &mut Merge, frame: &mut Frame<'_>, focused: bool, focus: Option<Stop>, body: Rect) {
    let Some(pull_request) = merge.tab_ref().and_then(|tab| tab.pr.clone()) else {
        // 0 data yet: the PR by its name (the title comes with the read)
        let name = merge
            .current()
            .map_or_default(|pr| format!("{} #{}", pr.repo, pr.number));

        let msg = match merge.tab_ref().and_then(|tab| tab.error.as_ref()) {
            Some(error) => format!("  {name}: {error}"),
            None => format!("  {name}: {} reading…", crate::ui::spinner::spin()),
        };

        frame.render_widget(
            Paragraph::new(Line::styled(msg, theme::muted())).wrap(ratatui::widgets::Wrap { trim: false }),
            body,
        );
        return;
    };

    let inner = Rect {
        x: body.x + 1,
        width: body.width.saturating_sub(2).min(MAX_WIDTH as u16),
        ..body
    };
    let rows = merge.rows(&pull_request, inner.width as usize, focused);
    let visible_height = inner.height as usize;
    let scroll = scroll_overview(merge, focus, &rows, visible_height);
    let input_at = draw_overview_rows(merge, frame, inner, &rows, scroll);

    draw_inline_input(merge, frame, focused, input_at);
}

pub(super) fn draw_inline_input(merge: &mut Merge, frame: &mut Frame<'_>, focused: bool, input_at: Option<Rect>) {
    if let Some(area) = input_at
        && let Some((edit, textarea)) = merge.tab().and_then(|tab| tab.input.edit.as_mut())
    {
        let label = match edit {
            Edit::Title => " title · enter: save · esc: drop ",
            Edit::Body => " description · ctrl+⏎: save · esc: drop ",
            Edit::Comment => " new comment · ctrl+⏎: post · esc: drop ",
            Edit::RequestChanges => " request changes · ctrl+⏎: post · esc: drop ",
            Edit::Reply(..) => " reply · ctrl+⏎: post · esc: drop ",
            Edit::Change(..) => " edit comment · ctrl+⏎: save · esc: drop ",
        };

        let block = Block::new()
            .borders(Borders::ALL)
            .border_style(theme::accent())
            .title(Span::styled(label, theme::accent()));
        let inside = block.inner(area);

        frame.render_widget(block, area);
        textarea.render(frame, inside, focused);
        merge.layout.edit_rect = inside;
    }

    merge.draw_menu(frame, focused);
}

/// The scroll that keeps the focused stop in view: all its rows (a comment's panel, the
/// description, an open editor); taller than the view: from its 1st row.
pub(super) fn scroll_overview(
    merge: &mut Merge,
    focus: Option<Stop>,
    rows: &[super::super::Row],
    visible_height: usize,
) -> usize {
    let tab = merge.tab().expect("a tab");
    let held = |row: &super::super::Row| row.stops.iter().any(|(_, _, stop)| Some(*stop) == focus);
    let first = rows.iter().position(held);
    let total: usize = rows.iter().map(|row| (row.input as usize).max(1)).sum();

    let end = first.map_or(0, |i| {
        let span: usize = rows[i..]
            .iter()
            .take_while(|row| row.input > 0 || held(row))
            .map(|row| (row.input as usize).max(1))
            .sum();

        i + span
    });

    if let Some(i) = first.filter(|_| !tab.free) {
        if i < tab.scroll {
            tab.scroll = i.saturating_sub(1);
        } else if end > tab.scroll + visible_height {
            tab.scroll = i.min(end.saturating_sub(visible_height));
        }
    }

    tab.scroll = tab.scroll.min(total.saturating_sub(visible_height));
    tab.hidden = (first.is_some_and(|i| i < tab.scroll), end > tab.scroll + visible_height);

    tab.scroll
}

fn draw_overview_rows(
    merge: &mut Merge,
    frame: &mut Frame,
    inner: Rect,
    rows: &[super::super::Row],
    scroll: usize,
) -> Option<Rect> {
    let mut y = inner.y;
    let mut input_at: Option<Rect> = None;

    for row in rows.iter().skip(scroll) {
        if y >= inner.bottom() {
            break;
        }

        if row.input > 0 {
            let height = row.input.min(inner.bottom() - y);

            input_at = Some(Rect {
                x: inner.x,
                y,
                width: inner.width,
                height,
            });
            y += height;
            continue;
        }

        let rect = Rect { y, height: 1, ..inner };

        frame.render_widget(Paragraph::new(row.line.clone()), rect);

        if row.stops.iter().any(|(_, _, stop)| *stop == Stop::Subs) {
            super::push_view_hits(merge, inner.x, y);
        }

        for &(x0, width, stop) in &row.stops {
            merge.layout.hits.push((
                Rect {
                    x: inner.x + x0,
                    y,
                    width: width.min(inner.width.saturating_sub(x0)),
                    height: 1,
                },
                stop,
            ));
        }

        for (from, to, target) in &row.targets {
            let x = inner.x + from;

            merge.layout.target_hits.push((
                Rect {
                    x,
                    y,
                    width: to.saturating_sub(*from).min(inner.right().saturating_sub(x)),
                    height: 1,
                },
                target.clone(),
            ));
        }

        y += 1;
    }

    input_at
}
