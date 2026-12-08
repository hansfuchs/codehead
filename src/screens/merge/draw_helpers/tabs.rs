use super::{Frame, Line, Merge, Paragraph, Rect, SLEEP, theme, view_tabs};

/// Row 0: when the PR was read (the views have their row under the checks).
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
        Rect { height: 1, ..area },
    );
}

/// The views row at X, Y (the overview draws it as 1 of its rows): where a click picks a view.
pub(super) fn push_view_hits(merge: &mut Merge, x: u16, y: u16) {
    let Some(tab) = merge.tab_ref() else { return };
    let comments = tab.pr.as_ref().map_or(0, |pr| pr.threads.len());
    let (_, cells) = view_tabs(tab.sub, comments, false, merge.wide());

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
    let (line, _) = view_tabs(tab.sub, comments, focused, merge.wide());

    frame.render_widget(Paragraph::new(line), row);
    push_view_hits(merge, row.x, row.y);
}
