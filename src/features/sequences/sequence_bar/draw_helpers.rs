use super::{
    Frame, Line, Paragraph, Rect, SequenceBar, Span, Style, Wrap, dur, kind_mark, rail_row, sequence_rail, theme,
};

impl SequenceBar {
    pub(super) fn draw_steps(&mut self, frame: &mut Frame, inner: Rect, focus: bool) {
        draw_steps_sequence_bar(self, frame, inner, focus);
    }
}

fn draw_detail_and_warnings(frame: &mut Frame<'_>, inner: Rect, detail_height: u16, mut y: u16, bar: &mut SequenceBar) {
    if detail_height > 0
        && let Some(node) = bar.nodes.get(bar.popup_state.cur)
    {
        let area = Rect {
            y,
            height: detail_height,
            ..inner
        };
        let mut lines = vec![Line::styled("─".repeat(usize::from(area.width)), theme::line())];
        let head = format!(
            "{} · {}{}",
            node.title,
            node.step
                .as_deref()
                .map_or("one-off".to_string(), |step| format!("step {step}")),
            if node.gate { " · gate" } else { "" }
        );

        lines.push(Line::styled(head, theme::bold()));

        for text_line in crate::domain::shortcuts::expand(&node.text).lines() {
            lines.push(Line::styled(text_line.to_string(), theme::text()));
        }

        if !node.done.is_empty() {
            lines.push(Line::styled(format!("done when: {}", node.done), theme::muted()));
        }

        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        y += detail_height;
    }

    for (i, row) in bar.warning_rows(usize::from(inner.width)).into_iter().enumerate() {
        let row_area = Rect {
            y: y + i as u16,
            height: 1,
            ..inner
        };

        frame.render_widget(
            Paragraph::new(Line::styled(row, Style::default().fg(theme::pal().error()))),
            row_area,
        );
    }
}

pub(super) fn step_row(
    run: &crate::engine::sequences::run::SequenceState,
    i: usize,
    node: &crate::engine::sequences::Resolved,
    bar: &SequenceBar,
) -> sequence_rail::Row {
    let last = run.history.iter().rev().find(|entry| entry.node == i);

    let (mark, mark_style) = if i == run.node && !run.finished {
        if run.wait.is_some() {
            ("⏸", theme::bold().fg(theme::pal().attention()))
        } else {
            ("●", theme::bold().fg(theme::pal().progress()))
        }
    } else {
        match last.map(|entry| entry.how.as_str()) {
            Some(how) if how.starts_with("skipped") => ("⤼", theme::muted()),
            Some("left") => ("·", theme::muted()),
            Some(_) => ("✓", Style::default().fg(theme::pal().success())),
            None => kind_mark(node, ("○", theme::muted())),
        }
    };

    let mut row = rail_row(node, mark, mark_style);

    // a gate codehead skipped: what held, in place of what it skips on
    if let Some(how) = last
        .map(|entry| entry.how.as_str())
        .filter(|how| how.starts_with("skipped ·"))
    {
        row.tags.retain(|tag| !tag.0.starts_with("skips when"));
        row.tags.push((how.to_string(), theme::muted()));
    }

    // a guest not in the roster: its tag muted, the owner's agent runs the step
    if bar.absent.contains(&node.agent)
        && let Some(tag) = row.tags.iter_mut().find(|tag| tag.0 == format!("@{}", node.agent))
    {
        tag.1 = theme::muted();
    }

    if let Some(entry) = last.filter(|_| i != run.node || run.finished) {
        row.tags.push((dur(entry.ms), theme::muted()));
    }

    if bar.warnings.iter().any(|(node, _)| *node == i) {
        row.tags.push(("!".into(), Style::default().fg(theme::pal().error())));
    }

    row
}

fn draw_steps_sequence_bar(bar: &mut SequenceBar, frame: &mut Frame, inner: Rect, focus: bool) {
    let Some(run) = bar.state.clone() else { return };

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled("every step runs on ", theme::muted()),
            Span::styled(format!("@{}", bar.agent), theme::text()),
        ])),
        Rect { height: 1, ..inner },
    );
    let warnings_height = bar.warning_rows(usize::from(inner.width)).len() as u16;

    let detail_height = if bar.detail { 8.min(inner.height / 2) } else { 0 };

    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2 + warnings_height + detail_height),
        ..inner
    };

    let rows: Vec<sequence_rail::Row> = bar
        .nodes
        .iter()
        .enumerate()
        .map(|(i, node)| step_row(&run, i, node, bar))
        .collect();

    let arcs = sequence_rail::arcs(&bar.nodes, |id| run.round(id));

    draw_rail(frame, bar, (list, focus), &rows, &arcs);
    let y = list.bottom();

    draw_detail_and_warnings(frame, inner, detail_height, y, bar);
}

/// ROWS and ARCS of BAR's popup in LIST, scrolled to its cursor.
pub(super) fn draw_rail(
    frame: &mut Frame,
    bar: &mut SequenceBar,
    (list, focus): (Rect, bool),
    rows: &[sequence_rail::Row],
    arcs: &[sequence_rail::Arc],
) {
    let state = &mut bar.popup_state;

    state.offset = crate::ui::dropdown::fit(state.offset, state.cur, rows.len(), usize::from(list.height));
    state.rows = sequence_rail::draw(
        frame.buffer_mut(),
        list,
        rows,
        arcs,
        Some(state.cur),
        focus,
        state.offset,
    );
}
