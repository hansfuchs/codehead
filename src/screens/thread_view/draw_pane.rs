use super::{Frame, Line, Pane, Paragraph, Rect, Span, View, theme};

impl View {
    pub(super) fn draw_pane(&mut self, frame: &mut Frame, area: Rect, changes_left: Option<Rect>) {
        if self.panes.pane == Pane::Files {
            draw_files_pane(self, frame, area, changes_left);
        } else if self.panes.pane == Pane::Merge {
            draw_merge_pane(self, frame, area, changes_left);
        } else if self.panes.pane == Pane::Chat {
            self.draw_stream(frame, area);
        } else {
            self.draw_changes_pane(frame, area, changes_left);
        }
    }

    pub(super) fn draw_changes_pane(&mut self, frame: &mut Frame, area: Rect, changes_left: Option<Rect>) {
        // wide: the stream in the chat column, the changes left (alt+\ toggles)
        let area = if let Some(left) = changes_left {
            self.draw_stream(frame, area);
            left
        } else {
            area
        };

        let area = self.draw_mini_chat(frame, area);

        self.layout.view_rect = area;
        self.draw_changes_with_repo_tabs(frame, area);

        if let Some(note) = self.panes.changes.take_note() {
            self.toast(note);
        }

        if self.panes.changes.take_committed() {
            self.after_commit();
        }

        // the CI fix: the failed log to the agents of the last message
        if let Some(log) = self.panes.changes.take_send() {
            let to = self.default_to().join(", ");

            self.send_prompt(&log);
            self.toast(format!("CI log sent to {to}"));
        }
    }
    pub(super) fn draw_mini_chat(&mut self, frame: &mut Frame, area: Rect) -> Rect {
        // narrow (0 split): the chat above the prompt, under the changes (its title row folds it)
        self.mini_chat_state.mini_rect = Rect::default();

        if self.layout.stream_rect == area && area.height >= 16 {
            draw_mini_chat_rows(self, frame, area)
        } else {
            area
        }
    }

    /// The repo tabs: 1 row on top of the review column (right of the panel, which keeps its
    /// full height); the branch tabs of the picked repo under them (1 branch too: the owner
    /// sees which branch shows). The changes view keeps the rows free, the tabs go into them.
    pub(super) fn draw_changes_with_repo_tabs(&mut self, frame: &mut Frame, area: Rect) {
        if self.checkout_state.checkouts.is_empty() {
            self.load_checkouts();
        }

        self.read_checkout_lands();
        let tabs = area.height > 6 && !self.checkout_state.checkouts.is_empty();
        let branches = tabs && area.height > 8 && self.checkout_state.branch_row();

        self.checkout_state.branch_focus &= branches;
        self.panes.changes.keep_head_rows(u16::from(tabs) + u16::from(branches));
        self.panes.changes.draw(frame, area);

        let row = self.panes.changes.head_rect();

        if row.height == 0 {
            return;
        }

        let focused = self.checkout_state.repo_focus && !self.panes.prompt_focus;

        // 1 column in: the label lines up with the summary row below it
        let line = |y: u16| Rect {
            x: row.x + 1,
            y,
            width: row.width.saturating_sub(1),
            height: 1,
        };
        let labels = self.checkout_state.repo_labels();

        // the accent pill: the tabs have the keys; else the picked repo as a panel pill
        self.checkout_state.checkout_tabs.i = self.checkout_state.repo();
        self.checkout_state.checkout_tabs.draw(
            frame,
            line(row.y),
            "repo  ",
            &labels,
            focused && !self.checkout_state.branch_focus,
        );

        if row.height < 2 {
            self.checkout_state.branch_tabs = crate::ui::tab_group::TabGroup::default();
            return;
        }

        let shown = self.checkout_state.shown_branches();
        let labels = self.checkout_state.branch_labels();

        self.checkout_state.branch_tabs.i = shown
            .iter()
            .position(|&i| i == self.checkout_state.checkout)
            .unwrap_or(0);
        self.checkout_state.branch_tabs.draw(
            frame,
            line(row.y + 1),
            "branch",
            &labels,
            focused && self.checkout_state.branch_focus,
        );
    }
}

/// The merge view in AREA; wide (LEFT): the stream in the chat column, the merge view left.
fn draw_merge_pane(view: &mut View, frame: &mut Frame<'_>, area: Rect, left: Option<Rect>) {
    let area = match left {
        Some(left) => {
            view.draw_stream(frame, area);
            left
        }
        None => area,
    };

    view.layout.view_rect = area;
    view.merge_sources(false);
    view.merge_state.merge.draw(frame, area, !view.panes.prompt_focus);

    if let Some(note) = view.merge_state.merge.detail.note.take() {
        view.toast(note);
    }
}

fn draw_mini_chat_rows(view: &mut View, frame: &mut Frame<'_>, area: Rect) -> Rect {
    let open = view.mini_chat_state.open(view.layout.short());

    let rows = if open { (area.height / 3).clamp(4, 14) } else { 0 };

    let title = Rect {
        y: area.bottom() - rows - 1,
        height: 1,
        ..area
    };
    let chat = Rect {
        y: title.bottom(),
        height: rows,
        ..area
    };

    let label = if open {
        "▾ chat · t: fold "
    } else {
        "▸ chat · t: open "
    };

    let busy = if view.thread.busy.is_empty() {
        String::new()
    } else {
        format!("· {} at work ", view.thread.busy.len())
    };

    let text = format!("─ {label}{busy}");
    let fill = usize::from(title.width).saturating_sub(unicode_width::UnicodeWidthStr::width(text.as_str()));

    frame.render_widget(
        Paragraph::new(Line::from(vec![
            Span::styled(text, theme::muted()),
            Span::styled("─".repeat(fill), theme::line()),
        ])),
        title,
    );
    view.mini_chat_state.mini_rect = title;
    view.layout.stream_rect = chat;

    if rows > 0 {
        view.draw_stream(frame, chat);
    }

    Rect {
        height: title.y - area.y,
        ..area
    }
}

/// The files view in AREA; wide (LEFT): the stream in the chat column, the files left (as the
/// changes view).
fn draw_files_pane(view: &mut View, frame: &mut Frame, area: Rect, left: Option<Rect>) {
    let files_area = match left {
        Some(left) => {
            view.draw_stream(frame, area);
            left
        }
        None => area,
    };

    view.layout.view_rect = files_area;
    view.panes.files.draw(frame, files_area);
}
