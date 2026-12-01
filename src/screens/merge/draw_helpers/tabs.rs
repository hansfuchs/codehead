use super::{Frame, Line, Merge, Paragraph, PrRef, Rect, SLEEP, Span, UnicodeWidthStr, theme, view_tabs};

pub(super) fn draw_pull_request_tabs(merge: &mut Merge, frame: &mut Frame<'_>, area: Rect, tabs_focused: bool) {
    let mut x = area.x + 1;
    let mut spans = Vec::new();

    for (i, pr) in merge.prs.iter().enumerate() {
        draw_pull_request_tab(
            &mut merge.layout.tab_hits,
            TabLabel {
                area,
                current: merge.cur,
                on: tabs_focused,
            },
            &mut x,
            &mut spans,
            i,
            pr,
        );
    }

    let hint = if merge.prs.len() > 1 { "  [ ]: PR" } else { "" };

    spans.push(Span::styled(hint, theme::muted()));
    frame.render_widget(Paragraph::new(Line::from(spans)), Rect { height: 1, ..area });
}

/// Row 1: when the PR was read (0 tabs: the views have their row under the checks).
pub(super) fn draw_read_state(merge: &Merge, frame: &mut Frame<'_>, area: Rect) {
    let (reading, busy, read_at) = merge
        .tab_ref()
        .map_or_default(|tab| (tab.reads.reading, tab.input.busy.is_some(), tab.reads.read_at));

    let state = if busy {
        " gh …".to_string()
    } else if merge.active.elapsed() > SLEEP {
        " asleep: a key wakes it".to_string()
    } else if reading {
        format!(" {} reading…", crate::ui::spinner::spin())
    } else {
        read_at.map_or_default(|at| format!(" read {}s ago · r: again", at.elapsed().as_secs()))
    };

    frame.render_widget(
        Paragraph::new(Line::styled(state, theme::muted())),
        Rect {
            y: area.y + 1,
            height: 1,
            ..area
        },
    );
}

/// The views row at X, Y (the overview draws it as 1 of its rows): where a click picks a view.
pub(super) fn push_view_hits(merge: &mut Merge, x: u16, y: u16) {
    let Some(tab) = merge.tab_ref() else { return };
    let comments = tab.pr.as_ref().map_or(0, |pr| pr.threads.len());
    let (_, cells) = view_tabs(tab.sub, comments, false);

    for (from, width, view) in cells {
        merge.layout.sub_hits.push((
            Rect {
                x: x + from,
                y,
                width,
                height: 1,
            },
            view,
        ));
    }
}

/// The views row over the changes view (the overview has it among its rows).
pub(super) fn draw_view_row(merge: &mut Merge, frame: &mut Frame<'_>, row: Rect, focused: bool) {
    let Some(tab) = merge.tab_ref() else { return };
    let comments = tab.pr.as_ref().map_or(0, |pr| pr.threads.len());
    let (line, _) = view_tabs(tab.sub, comments, focused);

    frame.render_widget(Paragraph::new(line), row);
    push_view_hits(merge, row.x, row.y);
}

pub(super) fn draw_pull_request_tab(
    tab_hits: &mut Vec<(Rect, usize)>,
    look: TabLabel,
    x: &mut u16,
    spans: &mut Vec<Span<'_>>,
    i: usize,
    pr: &PrRef,
) {
    let TabLabel { area, current, on } = look;
    let label = format!(" {} ", pr.label());
    let width = label.width() as u16;

    let style = theme::tab(i == current, on);

    tab_hits.push((
        Rect {
            x: *x,
            y: area.y,
            width,
            height: 1,
        },
        i,
    ));
    spans.push(Span::styled(label, style));
    spans.push(Span::raw(" "));
    *x += width + 1;
}

#[derive(Clone, Copy)]
pub(super) struct TabLabel {
    area: Rect,
    current: usize,
    on: bool,
}
