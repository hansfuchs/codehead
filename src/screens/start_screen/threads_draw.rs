use super::{App, Frame, Line, Paragraph, Rect, Span, Style, theme};

impl App {
    /// The rows of the views worktrees (0 thread) / claude (sessions) in AREA.
    pub(super) fn draw_threads(&mut self, frame: &mut Frame, area: Rect) {
        let height = area.height as usize;

        let Some(items) = &self.thread_list.worktrees else {
            return;
        };

        let vis = self.tvisible();

        if vis.is_empty() {
            draw_threads_empty(self, frame, area);
            return;
        }

        let hint = if self.thread_list.tlist.view == crate::features::thread_list::View::Claude {
            "enter: new thread, last response as context · c: context"
        } else {
            "enter: new task there · d: delete worktree"
        };

        frame.render_widget(
            Paragraph::new(Line::styled(format!(" {hint}"), theme::muted())),
            Rect { height: 1, ..area },
        );
        let rows = height.saturating_sub(1);

        self.thread_list.tcursor = self.thread_list.tcursor.min(vis.len() - 1);

        if self.thread_list.tcursor < self.thread_list.toffset {
            self.thread_list.toffset = self.thread_list.tcursor;
        } else if self.thread_list.tcursor >= self.thread_list.toffset + rows {
            self.thread_list.toffset = self.thread_list.tcursor + 1 - rows;
        }

        self.thread_list.toffset = self.thread_list.toffset.min(vis.len().saturating_sub(rows));
        let nw = items.len();
        let dim =
            self.thread_list.tlist.focus != crate::features::thread_list::Focus::List || self.thread_list.tlist.modal();

        for (row, &i) in vis.iter().enumerate().skip(self.thread_list.toffset).take(rows) {
            let rect = self.thread_row_rect(row);
            let highlighted = row == self.thread_list.tcursor;
            let style = super::notes_draw::row_style(highlighted && !dim, false);
            let spans = thread_row_spans(self, i, nw, items, highlighted, dim);

            frame.render_widget(Paragraph::new(Line::from(spans)).style(style), rect);
        }
    }

    /// The screen row of item ROW of `draw_threads`: the hint's row is above the 1st.
    pub(super) fn thread_row_rect(&self, row: usize) -> Rect {
        let list = self.thread_list.tlist.list;

        Rect {
            y: list.y + 1 + row.saturating_sub(self.thread_list.toffset) as u16,
            height: 1,
            ..list
        }
    }
}

fn thread_row_spans(
    app: &App,
    i: usize,
    nw: usize,
    items: &[super::Worktree],
    highlighted: bool,
    dim: bool,
) -> Vec<Span<'static>> {
    let on_pill = highlighted && !dim;

    let fg = |style: Style| {
        if on_pill {
            style.fg(theme::pal().on_accent)
        } else {
            style
        }
    };

    let muted = fg(theme::muted());

    if i >= nw {
        let session = &app.thread_list.sessions[i - nw];
        let ctx = app.in_context(&session.key());

        vec![
            Span::raw(" "),
            if ctx {
                Span::styled("↳ ", fg(theme::accent()))
            } else {
                Span::styled("› ", fg(theme::line()))
            },
            Span::styled(session.place(), fg(theme::bold())),
            Span::raw("  "),
            Span::styled(session.title.chars().take(60).collect::<String>(), fg(theme::text())),
            Span::styled(format!(" {}", session.when), muted),
        ]
    } else {
        let worktree = &items[i];
        let mut spans = vec![
            Span::raw(" "),
            Span::styled("› ", fg(theme::line())),
            Span::styled(worktree.branch.clone(), fg(theme::bold())),
            Span::styled(format!("  {}", worktree.path), muted),
        ];

        if worktree.unpushed > 0 {
            spans.push(Span::styled(
                format!(" {} unpushed", worktree.unpushed),
                fg(theme::fg(theme::pal().attention())),
            ));
        }

        spans.push(Span::styled(format!(" {}", worktree.when), muted));
        spans
    }
}

fn draw_threads_empty(app: &App, frame: &mut Frame<'_>, area: Rect) {
    let msg = if !app.thread_list.tlist.query().trim().is_empty() {
        "0 matches"
    } else if app.thread_list.tlist.view == crate::features::thread_list::View::Claude {
        "0 Claude Code sessions"
    } else {
        "0 worktrees without thread"
    };

    frame.render_widget(Paragraph::new(Line::styled(msg, theme::muted())), area);
}
