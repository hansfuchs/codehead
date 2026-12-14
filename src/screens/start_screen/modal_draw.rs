use super::{
    App, Block, BorderType, Borders, Clear, Constraint, Field, Frame, Layout, Line, Modal, Modifier, Paragraph, Rect,
    Screen, Span, Style, Tab, UnicodeWidthStr, hint, theme,
};

impl App {
    pub(super) fn draw_footer(&mut self, frame: &mut Frame, area: Rect) {
        let mut spans = vec![Span::raw(" ")];

        // a filter takes the letters: its mode badge first
        if self.compose.screen == Screen::Pick
            && (self.note_list.filter_editing || self.thread_list.tlist.filtering || self.agent_list.afilter_editing)
        {
            spans.extend(theme::mode_badge("filter", false));
        }

        let cmd = crate::infra::config::command_key().to_string();

        if !self.tabs_focus && self.compose.screen == Screen::Pick && self.tab == Tab::Merge {
            spans.extend(theme::hints(&self.merge_tab.hints()));
        }

        if self.threads_header_keys() {
            spans.extend(
                self.thread_list
                    .tlist
                    .hints()
                    .into_iter()
                    .flat_map(|(key, line)| hint(key, line)),
            );
        }

        let prompt_hints = [
            ("@", "agents"),
            (cmd.as_str(), "commands"),
            ("dir/", "paths"),
            ("ctrl+v", "image"),
            ("↑↓", "field"),
            ("⌘/ctrl+⏎", "start"),
            ("esc esc", "quit"),
        ];
        let hints = self.footer_hints(&prompt_hints);

        for (key, line) in hints {
            spans.extend(hint(key, line));
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), area);
        let mut right = Vec::new();

        if let Some((msg, _, err)) = &self.overlays.toast {
            push_toast(&mut right, msg, *err);
        }

        right.push(Span::styled(crate::infra::config::menu_key().label, theme::accent()));
        right.push(Span::styled(" menu ", theme::muted()));
        frame.render_widget(Paragraph::new(Line::from(right).right_aligned()), area);
    }

    /// The keys on a header row of the threads tab (space, status, views): its own hints, as
    /// ctrl+p's threads tab shows them.
    fn threads_header_keys(&self) -> bool {
        !self.tabs_focus
            && self.compose.screen == Screen::Pick
            && self.tab == Tab::Threads
            && !self.thread_list.tlist.filtering
            && self.thread_list.tlist.focus != crate::features::thread_list::Focus::List
    }

    fn footer_hints<'hint>(
        &'hint self,
        prompt_hints: &'hint [(&'hint str, &'hint str)],
    ) -> &'hint [(&'hint str, &'hint str)] {
        if !self.tabs_focus && self.compose.screen == Screen::Pick && self.tab == Tab::Merge {
            return &[];
        }

        if self.threads_header_keys() {
            return &[];
        }

        if matches!(self.overlays.modal, Some(Modal::Agent(_))) {
            return &[
                ("↑↓", "field"),
                ("←→", "choice"),
                ("enter", "pick"),
                ("ctrl+s", "save"),
                ("esc", "cancel"),
            ];
        }

        if self.tabs_focus {
            return &[("←→", "tab"), ("↓", "content"), ("esc esc", "quit")];
        }

        if self.compose.screen == Screen::Compose {
            return self.compose_footer_hints(prompt_hints);
        }

        pick_footer_hints(self)
    }
    fn compose_footer_hints<'hint>(
        &'hint self,
        prompt_hints: &'hint [(&'hint str, &'hint str)],
    ) -> &'hint [(&'hint str, &'hint str)] {
        if self.compose.field == Field::Devices {
            return &[
                ("↑↓", "move"),
                ("space", "run here"),
                ("type", "filter"),
                ("⌘/ctrl+⏎", "start"),
            ];
        }

        if self.compose.field == Field::Agents && self.compose.sidebar.shown() {
            return &[
                ("↑↓", "move"),
                ("space", "pick"),
                ("type", "filter"),
                ("ctrl+.", "flow"),
                ("⌘/ctrl+⏎", "start"),
            ];
        }

        if self.compose.field == Field::Agents {
            return &[
                ("↑↓←→", "move"),
                ("space", "pick"),
                ("ctrl+.", "flow"),
                ("enter", "notes"),
                ("⌘/ctrl+⏎", "start"),
            ];
        }

        if let Some(hints) = dropdown_footer_hints(self) {
            return hints;
        }

        self.field_footer_hints(prompt_hints)
    }
    fn field_footer_hints<'hint>(
        &'hint self,
        prompt_hints: &'hint [(&'hint str, &'hint str)],
    ) -> &'hint [(&'hint str, &'hint str)] {
        match self.compose.screen {
            Screen::Compose if self.compose.field == Field::Repo => {
                &[("enter", "pick repo"), ("↑↓", "field"), ("⌘/ctrl+⏎", "start")]
            }
            Screen::Compose if self.compose.field == Field::Where => {
                &[("enter", "choices"), ("↑↓", "field"), ("⌘/ctrl+⏎", "start")]
            }
            Screen::Compose if self.compose.field == Field::Issue => &[
                ("enter", "pick issue"),
                ("⌫", "issue off"),
                ("↑↓", "field"),
                ("⌘/ctrl+⏎", "start"),
            ],
            Screen::Compose if self.compose.field == Field::Opts => &[
                ("space", "check / uncheck"),
                ("↑↓", "box · field"),
                ("⌘/ctrl+⏎", "start"),
            ],
            Screen::Compose if self.compose.field == Field::Drafts => &[
                ("←→", "button"),
                ("enter", "press"),
                ("↓", "prompt"),
                ("⌘/ctrl+⏎", "start"),
                ("ctrl+s", "save draft"),
                ("F1-F5", "tabs"),
            ],
            Screen::Compose if self.compose.field == Field::Prompt => prompt_hints,
            Screen::Compose if self.compose.field == Field::Notes => &[
                ("enter", "pick notes"),
                ("⌫", "drop"),
                ("↑↓", "field"),
                ("⌘/ctrl+⏎", "start"),
            ],
            _ => &[
                ("↑↓", "field"),
                ("⌘/ctrl+⏎", "start"),
                ("ctrl+s", "save draft"),
                ("ctrl+.", "actions"),
                ("F1-F5", "tabs"),
                ("esc esc", "quit"),
            ],
        }
    }

    pub(super) fn frame(frame: &mut Frame, area: Rect, title: &str, width: u16, height: u16) -> Rect {
        let box_width = width.min(area.width.saturating_sub(2));
        let box_height = height.min(area.height.saturating_sub(2));
        let box_area = Rect {
            x: area.x + (area.width - box_width) / 2,
            y: area.y + (area.height - box_height) / 2,
            width: box_width,
            height: box_height,
        };

        // a modal: the screen behind it fades
        theme::dim(frame.buffer_mut(), area);
        frame.render_widget(Clear, box_area);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(format!(" {title} "), theme::accent_bold()))
            .style(theme::text());
        let inner = block.inner(box_area);

        frame.render_widget(block, box_area);

        Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        }
    }

    pub(super) fn draw_modal(&mut self, frame: &mut Frame, area: Rect) {
        let Some(modal) = &self.overlays.modal else { return };

        match modal {
            Modal::Confirm {
                title, question, yes, ..
            } => {
                self.preview.regions.buttons = confirm_buttons(frame, area, title, question, *yes);
            }
            // the agent screen: drawn in the body, its dropdown here over every row
            Modal::Agent(_) => self.draw_form_pick(frame, area),
            Modal::Info { title, lines, scroll } => {
                let width = lines.iter().map(ratatui::prelude::Line::width).max().unwrap_or(20) as u16 + 6;
                let height = lines.len() as u16 + 4;
                let inner = Self::frame(frame, area, title, width.clamp(40, 120), height);
                let [body, foot] = Layout::vertical([Constraint::Min(1), Constraint::Length(1)]).areas(inner);

                frame.render_widget(Paragraph::new(lines.clone()).scroll((*scroll, 0)), body);
                frame.render_widget(Paragraph::new(Line::from(hint("enter", "close"))), foot);
            }
        }
    }
}

fn push_toast(right: &mut Vec<Span<'_>>, msg: &String, err: bool) {
    right.push(Span::styled(
        format!("{msg}   "),
        Style::default().fg(if err {
            theme::pal().error()
        } else {
            theme::pal().success()
        }),
    ));
}

fn dropdown_footer_hints(app: &App) -> Option<&[(&str, &str)]> {
    match app.compose.screen {
        Screen::Compose if app.repository.where_menu.is_some() || app.issues.menu.is_some() => {
            Some(&[("↑↓", "move"), ("type", "filter"), ("enter", "pick"), ("esc", "close")])
        }
        Screen::Compose
            if app
                .flow_selection
                .flow_menu
                .as_ref()
                .is_some_and(|menu| menu.sub.is_some()) =>
        {
            Some(&[("↑↓", "step"), ("enter", "start here"), ("← esc", "flows")])
        }
        Screen::Compose if app.flow_selection.flow_menu.is_some() => Some(&[
            ("↑↓", "flow"),
            ("enter →", "its steps"),
            ("a-z", "jump"),
            ("0", "0 flow"),
            ("esc", "close"),
        ]),
        Screen::Compose if app.repository.repo_pick.is_some() => Some(&[
            ("↑↓", "dir"),
            ("←→", "out · in"),
            ("type", "filter"),
            ("~", "home"),
            ("enter", "pick"),
            ("esc", "close"),
        ]),
        Screen::Compose if app.draft_selection.drafts_menu.is_some() => {
            Some(&[("↑↓", "move"), ("enter", "load"), ("d", "delete"), ("esc", "back")])
        }
        _ => None,
    }
}

fn pick_footer_hints(app: &App) -> &[(&str, &str)] {
    match app.compose.screen {
        Screen::Pick if app.thread_list.tlist.filtering => {
            &[("type", "filter"), ("↑↓", "move"), ("enter / esc", "back to list")]
        }
        Screen::Pick if app.note_list.filter_editing => {
            &[("type", "filter"), ("↑↓", "move"), ("enter", "done"), ("esc", "clear")]
        }
        Screen::Pick if app.tab == Tab::Notes && app.cfg.copy_mode => &[
            ("↑↓", "move"),
            ("←→", "fold"),
            ("space", "select"),
            ("enter", "copy"),
            ("esc", "quit"),
        ],
        Screen::Pick if app.tab == Tab::Notes => &[
            ("↑↓", "move"),
            ("←→", "fold"),
            ("space", "select"),
            ("enter", "confirm"),
            ("esc", "new"),
        ],
        Screen::Pick if app.tab == Tab::Threads => &[
            ("↑↓", "move"),
            ("space", "select"),
            ("a", "archive"),
            ("e", "edit"),
            ("ctrl+.", "actions"),
            ("enter", "open"),
            ("ctrl+f", "filter"),
        ],
        Screen::Pick if app.tab == Tab::Settings => app.settings.as_ref().map_or(&[], |settings| settings.help()),
        Screen::Pick if app.tab == Tab::Flows => app.flows_help(),
        Screen::Pick if app.agent_list.afilter_editing => {
            &[("type", "filter"), ("↑↓", "move"), ("enter / esc", "back to cards")]
        }
        _ => &[
            ("↑↓←→", "move"),
            ("ctrl+f", "filter"),
            ("enter", "edit"),
            ("F1-F5", "tabs"),
        ],
    }
}

fn confirm_buttons(frame: &mut Frame<'_>, area: Rect, title: &str, question: &str, yes: bool) -> Vec<(Rect, bool)> {
    let width = (question.width() as u16 + 8).clamp(44, 90);
    let rows = crate::ui::text_wrap::rows(
        question,
        usize::from(width.min(area.width.saturating_sub(2)).saturating_sub(4)),
    );
    let row_count = rows.len().max(1) as u16;
    let inner = App::frame(frame, area, title, width, row_count + 6);
    let [_, question_rows, _, button_row] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(row_count),
        Constraint::Length(1),
        Constraint::Length(1),
    ])
    .areas(inner);

    frame.render_widget(
        Paragraph::new(
            rows.into_iter()
                .map(|row| Line::styled(row, theme::text()).centered())
                .collect::<Vec<_>>(),
        ),
        question_rows,
    );
    let labels = [(true, "  yes (y)  "), (false, "  no (n/esc)  ")];
    let total: u16 = labels.iter().map(|(_, label)| label.width() as u16).sum::<u16>() + 2;
    let mut x = button_row.x + button_row.width.saturating_sub(total) / 2;
    let mut buttons = Vec::new();

    for (is_yes, label) in labels {
        let focused = is_yes == yes;

        let style = if focused {
            theme::pill().add_modifier(Modifier::BOLD)
        } else {
            Style::default().bg(theme::pal().surface0).fg(theme::pal().text)
        };

        let button = Rect {
            x,
            y: button_row.y,
            width: label.width() as u16,
            height: 1,
        };

        frame.render_widget(Paragraph::new(label).style(style), button);
        buttons.push((button, is_yes));
        x += button.width + 2;
    }

    buttons
}
