use super::{
    Block, BorderType, Borders, Clear, Frame, Line, Mode, Paragraph, Rect, SequenceBar, Span, kind_mark, rail_row,
    sequence_rail, sequences, theme,
};
use crate::ui::filter_row;

impl SequenceBar {
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, focus: bool) {
        self.popup_state.bar = Rect::default();
        self.popup_state.popup = Rect::default();
        self.popup_state.rows.clear();

        if area.is_empty() {
            return;
        }

        let anchor = Rect {
            y: area.bottom() - 1,
            height: 1,
            ..area
        };

        self.popup_state.bar = anchor;
        frame.render_widget(Clear, anchor);
        let (spans, style) = self.bar_line(anchor.width);

        let style = if self.popup_state.hover {
            style.bg(theme::pal().surface1)
        } else {
            style
        };

        frame.render_widget(Paragraph::new(Line::from(spans)).style(style), anchor);

        if !self.popup_state.open || area.height < 5 {
            return;
        }

        let popup = Rect {
            height: area.height - 1,
            ..area
        };

        self.popup_state.popup = popup;
        frame.render_widget(Clear, popup);
        let (title, keys) = self.frame_text();
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(format!(" {title} "), theme::accent_bold()))
            .title_bottom(theme::frame_hints(keys, popup.width).right_aligned());
        let inner = block.inner(popup);

        frame.render_widget(block, popup);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };
        if inner.height == 0 {
            return;
        }

        draw_mode(frame, focus, inner, self);
    }
}

fn draw_mode(frame: &mut Frame<'_>, focus: bool, inner: Rect, bar: &mut SequenceBar) {
    match bar.popup_state.mode.clone() {
        Mode::Steps => bar.draw_steps(frame, inner, focus),
        Mode::Pick(query) => {
            draw_sequence_picker(frame, focus, inner, &query, bar);
        }
        Mode::How(slug) => {
            draw_switch_choices(frame, focus, inner, &slug, bar);
        }
        Mode::Start(slug) => {
            draw_start_step(frame, focus, inner, bar, &slug);
        }
    }
}

fn draw_start_step(frame: &mut Frame<'_>, focus: bool, inner: Rect, bar: &mut SequenceBar, slug: &str) {
    let Some(sequence) = bar.lib.sequence(slug).cloned() else {
        return;
    };

    frame.render_widget(
        Paragraph::new(Line::styled(format!("{}: start at", sequence.name), theme::bold())),
        Rect { height: 1, ..inner },
    );
    let nodes = sequences::resolve(&sequence, &bar.lib);

    let rows: Vec<sequence_rail::Row> = nodes
        .iter()
        .map(|node| {
            let (mark, style) = kind_mark(node, ("○", theme::muted()));

            rail_row(node, mark, style)
        })
        .collect();

    let arcs = sequence_rail::arcs(&nodes, |_| 0);
    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };

    super::draw_helpers::draw_rail(frame, bar, (list, focus), &rows, &arcs);
}

fn draw_switch_choices(frame: &mut Frame<'_>, focus: bool, inner: Rect, slug: &str, bar: &mut SequenceBar) {
    let name = bar
        .lib
        .sequence(slug)
        .map_or(slug.to_string(), |sequence| sequence.name.clone());
    let cur = bar.state.as_ref().map_or(String::new(), |run| run.title.clone());
    let left = bar
        .state
        .as_ref()
        .map_or(0, |run| bar.nodes.len().saturating_sub(run.node));

    frame.render_widget(
        Paragraph::new(Line::styled(format!("change sequence: {cur} → {name}"), theme::bold())),
        Rect { height: 1, ..inner },
    );
    let rows = vec![
        (
            "switch now".to_string(),
            "the running turn stops at its next tool boundary; then the start step".to_string(),
        ),
        (
            "after current sequence".to_string(),
            format!("{} of {cur} left", crate::domain::naming::counted(left, "step")),
        ),
        ("cancel".to_string(), String::new()),
    ];

    bar.list(
        frame,
        Rect {
            y: inner.y + 2,
            height: inner.height.saturating_sub(2),
            ..inner
        },
        &rows,
        focus,
    );
}

fn draw_sequence_picker(frame: &mut Frame<'_>, focus: bool, inner: Rect, query: &str, bar: &mut SequenceBar) {
    let look = filter_row::Look {
        place: "sequences",
        focused: true,
        matches: "name",
        count: &filter_row::count(query, bar.picks(query).len(), bar.lib.sequences.len()),
        ..Default::default()
    };

    filter_row::draw_text(
        frame,
        Rect {
            height: filter_row::HEIGHT.min(inner.height),
            ..inner
        },
        query,
        &look,
    );
    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };

    let rows: Vec<(String, String)> = bar
        .picks(query)
        .into_iter()
        .map(|i| {
            let sequence = &bar.lib.sequences[i];
            let cur = bar.state.as_ref().is_some_and(|run| run.sequence == sequence.slug);

            (
                format!("{}{}", sequence.name, if cur { " (current)" } else { "" }),
                format!(
                    "{} · {}",
                    crate::domain::naming::counted(sequence.steps.len(), "step"),
                    sequence.description
                ),
            )
        })
        .collect();

    bar.list(frame, list, &rows, focus);
    filter_row::mark(frame.buffer_mut(), list, query);
}
