use super::super::overview::MAX_WIDTH;
use super::{Edit, Frame, Line, Merge, Paragraph, Rect, Stop, theme};

pub(super) fn draw_overview(merge: &mut Merge, frame: &mut Frame<'_>, focused: bool, focus: Option<Stop>, body: Rect) {
    let Some(pull_request) = merge.tab_ref().and_then(|tab| tab.pr.clone()) else {
        // 0 data yet: the PR by its name (the title comes with the read)
        let name = merge
            .current()
            .map_or_default(|pr| format!("{} #{}", pr.repo, pr.number));

        let msg = match merge.tab_ref().and_then(|tab| tab.error.as_ref()) {
            Some(error) => format!(" {name}: {error}"),
            None => format!(" {name}: {} reading…", crate::ui::spinner::spin()),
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
    let (rows, comments) = merge.rows(&pull_request, inner.width as usize, focused);
    let visible_height = inner.height as usize;
    let scroll = scroll_overview(merge, focus, &rows, visible_height, false);
    let mut input_at = draw_overview_rows(merge, frame, inner, &rows, scroll);

    if merge.wide() {
        let right = merge.layout.right;
        let scroll = scroll_overview(merge, focus, &comments, visible_height, true);

        input_at = draw_overview_rows(merge, frame, right, &comments, scroll).or(input_at);
    }

    draw_inline_input(merge, frame, focused, input_at);
}

pub(super) fn draw_inline_input(merge: &mut Merge, frame: &mut Frame<'_>, focused: bool, input_at: Option<Rect>) {
    if let Some(area) = input_at
        && let Some((edit, textarea)) = merge.tab().and_then(|tab| tab.input.edit.as_mut())
    {
        let label = match edit {
            Edit::Title => " title · enter: save · esc: drop ",
            Edit::Body => " description · ctrl+enter: save · esc: drop ",
            Edit::Comment => " new comment · ctrl+enter: post · esc: drop ",
            Edit::RequestChanges => " request changes · ctrl+enter: post · esc: drop ",
            Edit::Reply(..) => " reply · ctrl+enter: post · esc: drop ",
            Edit::Change(..) => " edit comment · ctrl+enter: save · esc: drop ",
        };

        let inside = super::super::views::input_box(frame, area, label, theme::accent());

        textarea.render(frame, inside, focused);
        theme::fill(frame.buffer_mut(), area, theme::section());
        merge.layout.edit_rect = inside;
    }

    merge.draw_menu(frame, focused);
}

/// The scroll that keeps the focused stop in view: all its rows (a comment's panel, the
/// description, an open editor); taller than the view: from its 1st row. RIGHT: ROWS are the
/// right pane's, with its own scroll.
pub(super) fn scroll_overview(
    merge: &mut Merge,
    focus: Option<Stop>,
    rows: &[super::super::Row],
    visible_height: usize,
    right: bool,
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

    let mut scroll = if right { tab.scroll_right } else { tab.scroll };

    if let Some(i) = first.filter(|_| !tab.free) {
        if i < scroll {
            scroll = i.saturating_sub(1);
        } else if end > scroll + visible_height {
            scroll = i.min(end.saturating_sub(visible_height));
        }
    }

    scroll = scroll.min(total.saturating_sub(visible_height));

    // the pane of the focused stop says what ↑↓ scroll (the left one: drawn 1st)
    if !right || first.is_some() {
        tab.hidden = (first.is_some_and(|i| i < scroll), end > scroll + visible_height);
        tab.focus_right = right;
    }

    if right {
        tab.scroll_right = scroll;
    } else {
        tab.scroll = scroll;
    }

    scroll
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

        // the view tabs: their labels in the column of the text, the blank of the chip left of it
        let subs = row.stops.iter().any(|(_, _, stop)| *stop == Stop::Subs);
        let inner = if subs { theme::outdent(inner) } else { inner };
        let rect = Rect { y, height: 1, ..inner };

        frame.render_widget(Paragraph::new(row.line.clone()), rect);

        if subs {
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
