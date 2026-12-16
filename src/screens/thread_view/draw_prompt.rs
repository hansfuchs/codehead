use super::{Color, Frame, Line, Paragraph, Rect, Span, Style, View, theme};

impl View {
    pub(super) fn draw_prompt(
        &mut self,
        frame: &mut Frame,
        input: Rect,
        bubble: Rect,
        search: Rect,
    ) -> Option<Vec<String>> {
        // the input box as a sidebar section: its title the accent while the prompt takes the
        // keys (the focused pane), the shell color in shell mode
        let keys =
            (!self.side_view() || self.panes.prompt_focus) && self.agents.agents_focus.is_none() && self.menu.is_none();

        let edge = if self.shell_mode() {
            theme::fg(theme::shell())
        } else if keys {
            theme::accent()
        } else {
            theme::muted()
        };

        let title = if self.shell_mode() { " shell" } else { " prompt" };

        draw_section_title(frame, bubble, title, edge);

        self.draw_recipients(frame, bubble);
        self.draw_ask_hint(frame, bubble);

        self.layout.input_rect = input;
        let menu_open = self.menu.is_some();

        // an open ask with the focus: 0 cursor in the prompt (its keys go to the ask)
        let ask_keys = !self.thread.asks.is_empty() && self.ask.focus && !self.ask.sent;
        let prompt_keys = !self.side_view() || self.panes.prompt_focus;

        self.prompt.input.render(
            frame,
            self.layout.input_rect,
            !menu_open && !ask_keys && prompt_keys && !self.find.focus,
        );

        self.find.render(frame, search);

        let comp_cmds = if self.comp_on() { Some(self.shell_cmds()) } else { None };

        if let Some(cmds) = &comp_cmds {
            self.prompt
                .comp
                .render_suggestion(frame, &self.prompt.input, cmds, self.layout.input_rect);
        }

        theme::fill(frame.buffer_mut(), bubble, theme::section());

        comp_cmds
    }

    /// Who gets the message: `→ NAME, NAME` in the box's title row, after the title.
    fn draw_recipients(&mut self, frame: &mut Frame, bubble: Rect) {
        if self.shell_mode() || self.agents.members.is_empty() || bubble.width < 12 {
            return;
        }

        let names: Vec<(String, Color)> = self
            .recipients()
            .into_iter()
            .map(|name| {
                let color = self.color(&name);

                (name, color)
            })
            .collect();

        let label = recipient_label(&names, usize::from(bubble.width) - 4 - TITLE_WIDTH);
        let label_w = label.iter().map(|span| span.content.chars().count()).sum::<usize>() as u16;
        let x = bubble.x + TITLE_WIDTH as u16;

        frame.render_widget(
            Paragraph::new(Line::from(label)),
            Rect {
                x,
                y: bubble.y,
                width: label_w.min(bubble.right().saturating_sub(x + 1)),
                height: 1,
            },
        );
    }

    pub(super) fn draw_ask_hint(&mut self, frame: &mut Frame, bubble: Rect) {
        // a flow's wait: what ctrl+enter (the prompt) or enter (the picker) does now
        if let Some(label) = self.wait_hint(usize::from(bubble.width.saturating_sub(7))) {
            draw_ask_hint_label(frame, bubble, &label);
            return;
        }

        // asks: what the keys do now, in the bubble's bottom border
        if !self.thread.asks.is_empty() && self.prompt.input.is_empty() && self.ask.focus {
            draw_ask_hint_label(frame, bubble, " ↑↓: move · 1-9: pick · enter: answer ");
        }
    }
}

/// Cells of the title (` prompt`), before the recipients.
const TITLE_WIDTH: usize = 7;

/// ` → NAME, NAME ` in WIDTH columns: the names that do not fit fold into `+n`.
fn recipient_label(names: &[(String, Color)], width: usize) -> Vec<Span<'static>> {
    let mut label = vec![Span::styled(" → ", theme::muted())];
    let mut used = 4;

    for (i, (name, color)) in names.iter().enumerate() {
        let left = names.len() - i;
        let fold = format!(", +{left}");
        let reserve = if left > 1 { fold.len() } else { 0 };

        if i > 0 && used + 2 + name.chars().count() + reserve > width {
            label.push(Span::styled(fold, theme::muted()));
            break;
        }

        if i > 0 {
            label.push(Span::styled(", ", theme::muted()));
            used += 2;
        }

        let name = crate::ui::thread_card::fit(name, width.saturating_sub(used + reserve));

        used += name.chars().count();
        label.push(Span::styled(name, Style::default().fg(*color)));
    }

    label.push(Span::raw(" "));
    label
}

fn draw_ask_hint_label(frame: &mut Frame<'_>, bubble: Rect, label: &str) {
    let label_w = label.chars().count() as u16;

    if bubble.width > label_w + 6 {
        frame.render_widget(
            Paragraph::new(Span::styled(label.to_string(), theme::accent())),
            Rect {
                x: bubble.right() - 3 - label_w,
                y: bubble.bottom().saturating_sub(1),
                width: label_w,
                height: 1,
            },
        );
    }
}

/// The box's title row: TITLE in STYLE on the section title bg (the rest of the box: the
/// section bg, filled once all is drawn).
fn draw_section_title(frame: &mut Frame, bubble: Rect, title: &str, style: Style) {
    let buf = frame.buffer_mut();
    let bottom = bubble.bottom().saturating_sub(1);

    // the cells under the box: 0 old glyph (a header line, a border) stays
    for x in bubble.x..bubble.right() {
        buf[(x, bubble.y)].reset();
        buf[(x, bottom)].reset();
    }

    for y in bubble.y..bubble.bottom() {
        buf[(bubble.x, y)].reset();
        buf[(bubble.right().saturating_sub(1), y)].reset();
    }

    frame.render_widget(
        Paragraph::new(Span::styled(title.to_string(), style)).style(theme::panel()),
        Rect { height: 1, ..bubble },
    );
}
