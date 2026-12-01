use super::{Body, Frame, Line, PANEL_MIN, Paragraph, Rect, Span, View, code_bg, theme};

impl View {
    /// The view in AREA: a read's new diffs dissolve in.
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        self.draw_now(frame, area);
        self.layout.fx.apply(frame, area, self.layout.version);
    }

    /// The host draws ROWS rows of its own on top of the review column (0: none).
    pub(crate) fn keep_head_rows(&mut self, rows: u16) {
        self.layout.head_rows = rows;
    }

    /// The rows kept for the host, as of the last draw.
    pub(crate) fn head_rect(&self) -> Rect {
        self.layout.head_rect
    }

    pub(super) fn draw_now(&mut self, frame: &mut Frame, area: Rect) {
        draw_now_view(self, frame, area);
    }
}

/// The summary row and the filter row (they stay while the rows scroll).
fn draw_bars(frame: &mut Frame, view: &mut View) {
    frame.render_widget(Paragraph::new(view.summary()), view.layout.summary_rect);
    let filtered = !view.filter_state.filter.trim().is_empty();

    if view.filter_state.filtering {
        // pill, the input, the hint at the right
        let bar = view.layout.filter_rect;
        let hint = "  enter: 1st hit · esc: clear";
        let hint_width = (hint.chars().count() as u16).min(bar.width.saturating_sub(16));

        frame.render_widget(
            Paragraph::new(Line::from(vec![Span::styled(" f ", theme::pill()), Span::raw(" ")])),
            bar,
        );
        let input = Rect {
            x: bar.x + 4,
            width: bar.width.saturating_sub(4 + hint_width),
            ..bar
        };

        view.filter_state.filter_ta.render(frame, input, true);
        frame.render_widget(
            Paragraph::new(Span::styled(hint, theme::muted())),
            Rect {
                x: input.right(),
                width: hint_width,
                ..bar
            },
        );
        return;
    }

    let line = if filtered {
        Line::from(vec![
            Span::styled(" f ", theme::muted()),
            Span::styled(format!(" {}", view.filter_state.filter), theme::accent()),
            Span::styled("  ctrl+f: edit · esc: clear", theme::muted()),
        ])
    } else {
        Line::styled(" f  filter by name or content", theme::muted())
    };

    frame.render_widget(Paragraph::new(line), view.layout.filter_rect);
}

/// The rows pinned on top while row TOP shows: its box's head (+ the why under it), once
/// the head scrolled out of view. 0: TOP is a head, between the boxes or after one.
fn pinned(top: usize, view: &View) -> Vec<usize> {
    let Some(row) = view.layout.rows.get(top) else {
        return Vec::new();
    };

    if row.head
        || matches!(
            row.body,
            Body::Blank | Body::Group(..) | Body::Hits(_) | Body::Conflict | Body::Foot
        )
    {
        return Vec::new();
    }

    let Some(head) = view.layout.rows[..top]
        .iter()
        .rposition(|above| above.head && above.file == row.file)
    else {
        return Vec::new();
    };

    let mut rows = vec![head];

    if view
        .layout
        .rows
        .get(head + 1)
        .is_some_and(|next| next.body == Body::Why)
    {
        rows.push(head + 1);
    }

    rows
}

/// Row I of the rows in RECT: its line, the selection's tint, the code background, the cursor.
fn draw_row(frame: &mut Frame, rect: Rect, i: usize, x0: u16, width: u16, view: &View) {
    frame.render_widget(Paragraph::new(view.line(i)), rect);
    let buf = frame.buffer_mut();

    if view.selected(i) {
        // a selected line: a bar in the gutter, its text on the selection tint (the sign
        // column keeps its color)
        theme::picked(buf, rect, Some(rect.x), true);
    }

    // a file's rows: the code's dark background
    if view.layout.rows.get(i).is_some_and(|row| {
        matches!(
            row.body,
            Body::Why
                | Body::Note(_)
                | Body::Hunk(_)
                | Body::Diff(..)
                | Body::Side(..)
                | Body::Finding(..)
                | Body::Comment(..)
                | Body::Gh(..)
        )
    }) {
        let bg = code_bg();

        tint_code_background(rect, buf, bg);
    }

    if view
        .layout
        .rows
        .get(i)
        .is_some_and(|row| matches!(row.body, Body::Head | Body::Foot))
    {
        join_rule(frame.buffer_mut(), rect);
    }

    // the cursor line: on the accent, as the cursor row of every list
    if i == view.at && !view.scm.focus {
        theme::cursor_row(frame.buffer_mut(), Rect { x: x0, width, ..rect });
        frame.render_widget(
            Paragraph::new(Span::styled("▌", theme::accent())),
            Rect {
                x: x0 + width,
                width: 1,
                ..rect
            },
        );
    }
}

/// A file's rule in RECT up to what is left and right of the view: through the cursor's column,
/// and a line there (the panel's, the chat column's) takes a joint. 0 line: the rule ends.
fn join_rule(buf: &mut ratatui::prelude::Buffer, rect: Rect) {
    let style = buf
        .cell((rect.x, rect.y))
        .map_or_else(theme::line, ratatui::buffer::Cell::style);

    if let Some(cell) = buf.cell_mut((rect.right(), rect.y)) {
        cell.set_symbol("─").set_style(style);
    }

    let joints = [(rect.x.checked_sub(1), "├"), (rect.right().checked_add(1), "┤")];

    for (x, joint) in joints {
        if let Some(cell) = x.and_then(|x| buf.cell_mut((x, rect.y)))
            && cell.symbol() == "│"
        {
            cell.set_symbol(joint);
        }
    }
}

fn tint_code_background(rect: Rect, buf: &mut ratatui::prelude::Buffer, bg: ratatui::prelude::Color) {
    for x in rect.x..rect.right() {
        if let Some(cell) = buf.cell_mut((x, rect.y))
            && cell.bg == ratatui::style::Color::Reset
        {
            cell.set_bg(bg);
        }
    }
}

fn layout_review_rows(area: Rect, view: &mut View) -> (bool, Rect) {
    let bars = area.height >= 6;

    view.layout.summary_rect = if bars {
        Rect { height: 1, ..area }
    } else {
        Rect::default()
    };

    view.layout.filter_rect = if bars {
        Rect {
            y: area.y + 1,
            height: 1,
            ..area
        }
    } else {
        Rect::default()
    };

    let area = if bars {
        Rect {
            y: area.y + 2,
            height: area.height - 2,
            ..area
        }
    } else {
        area
    };

    view.layout.area = area;
    view.layout.shown_rows.clear();

    (bars, area)
}

fn draw_review_rows(frame: &mut Frame<'_>, bars: bool, area: Rect, msg: Option<String>, width: u16, view: &mut View) {
    if let Some(message) = msg {
        frame.render_widget(
            Paragraph::new(Line::styled(message, theme::muted())).wrap(ratatui::widgets::Wrap { trim: false }),
            area,
        );
    } else {
        view.build(width);
        view.show_wanted();
        view.build(width);

        if bars {
            draw_bars(frame, view);
        }

        let height = usize::from(area.height);

        // the cursor in view; a box header 1 row below the top when it can
        if view.at < view.top + 1 {
            view.top = view.at.saturating_sub(1);
        } else if view.at >= view.top + height {
            view.top = view.at + 1 - height;
        }

        view.top = view.top.min(view.layout.rows.len().saturating_sub(height));

        // the cursor's box head pinned on top: the cursor stays below it
        let pin = pinned(view.top, view).len();

        if pin > 0 && view.at < view.top + pin && !view.layout.rows[view.at].head {
            view.top = view.at.saturating_sub(pin);
        }

        let pinned = pinned(view.top, view);

        // only the rows in view get made: O(rows on screen) per frame
        for y in view.top..(view.top + height).min(view.layout.rows.len()) {
            let offset = y - view.top;
            let row = pinned.get(offset).copied().unwrap_or(y);
            let rect = Rect {
                x: area.x,
                y: area.y + offset as u16,
                width,
                height: 1,
            };

            draw_row(frame, rect, row, area.x, width, view);
            view.layout.shown_rows.push(row);
        }

        view.see_replies();
    }
}

fn poll_before_draw(view: &mut View) {
    if view.poll_review() {
        view.layout.built = None;
    }

    if view.poll_ship() {
        view.layout.built = None;
    }

    if view.poll_op() {
        view.layout.built = None;
    }

    if view.poll_push_lock() {
        view.layout.built = None;
    }

    if view.poll_rank() {
        view.layout.built = None;
    }

    if view.poll() {
        view.layout.built = None;
        view.layout.version += 1;
    }

    view.sync_stash(false);
    view.sync_comments();
    view.stale |= view.git_changed();

    if view.stale && view.loading.is_none() {
        view.stale = false;
        view.refresh(true);
    }

    view.refresh(false);
}

fn draw_now_view(view: &mut View, frame: &mut Frame, area: Rect) {
    let full = area;

    poll_before_draw(view);

    // the panel left (ctrl+b; room permitting), a line, the review right
    let panel = view.scm.shown && area.width >= PANEL_MIN;

    let (panel_rect, area) = if panel {
        let panel_width = (area.width / 4).clamp(30, 46);

        // 0 divider: the panel's solid bg (as the chat view's sidebar) ends 1 empty column left of the review
        (
            Rect {
                width: panel_width,
                ..area
            },
            Rect {
                x: area.x + panel_width + 1,
                width: area.width - panel_width - 1,
                ..area
            },
        )
    } else {
        view.scm.focus = false;
        view.scm.rect = Rect::default();
        (Rect::default(), area)
    };

    // the host's rows: on top of the review only, the panel starts 1 row higher
    let head_rows = view.layout.head_rows.min(area.height);

    view.layout.head_rect = Rect {
        height: head_rows,
        ..area
    };
    let area = Rect {
        y: area.y + head_rows,
        height: area.height - head_rows,
        ..area
    };

    // the panel's commit in the review's place
    if let Some(peek) = view.peek.as_mut() {
        peek.draw_now(frame, area);

        if panel {
            draw_side_panel(view, frame, panel_rect);
        }

        view.draw_modal(frame, full);
        return;
    }

    // the summary row and the filter row on top (room permitting), the rows below
    let (bars, area) = layout_review_rows(area, view);

    let msg = if let Some(error) = &view.error {
        Some(format!("  changes: {error}"))
    } else if view.changes.files.is_empty() {
        Some(if view.loaded.is_none() {
            "  reading changes…".to_string()
        } else {
            format!("  0 changes · {}", view.against())
        })
    } else {
        None
    };

    let width = area.width.saturating_sub(1);

    draw_review_rows(frame, bars, area, msg, width, view);

    if panel {
        draw_side_panel(view, frame, panel_rect);
    }

    view.draw_modal(frame, full);
}

/// The source control panel on the section bg, as the chat view's sidebar.
fn draw_side_panel(view: &mut View, frame: &mut Frame, panel: Rect) {
    view.draw_panel(frame, panel);
    theme::fill(frame.buffer_mut(), panel, theme::section());
}
