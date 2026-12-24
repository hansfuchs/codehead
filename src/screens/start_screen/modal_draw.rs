use super::agent_upgrades::DONE;
use super::{
    App, Block, BorderType, Borders, Clear, Constraint, Field, Frame, Layout, Line, Modal, Modifier, Paragraph, Rect,
    Screen, Span, Style, Tab, UnicodeWidthStr, hint_line, theme,
};
use crate::ui::keys::SEND_KEY;
use std::borrow::Cow;

/// Most columns of the footer.
const FOOTER_MAX: u16 = 160;

impl App {
    pub(super) fn draw_footer(&mut self, frame: &mut Frame, area: Rect) {
        // a very wide window: the hints on the right stay near the content
        let area = Rect {
            width: area.width.min(FOOTER_MAX),
            ..area
        };
        let mut spans = vec![Span::raw(" ")];

        // a filter takes the letters: its mode badge first
        if self.thread_list.tlist.filtering
            || self.compose.screen == Screen::Pick && (self.note_list.filter_editing || self.agent_list.afilter_editing)
        {
            spans.extend(theme::mode_badge("search", false));
        }

        let cmd = crate::infra::config::command_key().to_string();

        let prompt_hints = [
            (SEND_KEY, "start"),
            ("@", "agents"),
            (cmd.as_str(), "commands"),
            ("dir/", "paths"),
            ("ctrl+v", "image"),
            ("↑↓", "field"),
            ("ctrl+c twice", "quit"),
        ];
        let hints = self.footer_hints(&prompt_hints);

        let focus = self.focus_footer();

        // the badge and the way out stay under a toast
        let held = focus.as_ref().map_or(0, |(badge, line)| {
            Line::from(theme::mode_badge(badge, false)).width() + Line::from(theme::way_out(line)).width() + 4
        });

        let right = self.footer_right(focus.is_none(), area.width.saturating_sub(held as u16));

        // the right side first: the keys left of it end where it starts, at a whole hint
        let [left_area, right_area] =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(right.width() as u16)]).areas(area);

        if let Some((badge, _)) = &focus {
            spans.extend(theme::mode_badge(badge, false));
        }

        let merge = !self.tabs_focus && self.compose.screen == Screen::Pick && self.tab == Tab::Merge;

        let line = focus
            .map(|(_, hints)| hints)
            .or_else(|| {
                self.threads_popup_open()
                    .then(|| hint_line(&self.thread_list.tlist.hints()))
            })
            .or_else(|| merge.then(|| self.merge_tab.hints()))
            .unwrap_or_else(|| hint_line(&hints));

        let used = Line::from(spans.clone()).width() as u16 + 2;

        spans.extend(theme::hints(theme::fit_hints(
            &line,
            left_area.width.saturating_sub(used),
        )));
        frame.render_widget(Paragraph::new(Line::from(spans)), left_area);
        frame.render_widget(Paragraph::new(right), right_area);
    }

    /// The toast, else with KEYS the 2 keys that work everywhere.
    fn footer_right(&self, keys: bool, room: u16) -> Line<'static> {
        let mut right = Vec::new();

        if let Some((msg, _, err)) = &self.overlays.toast {
            push_toast(&mut right, &theme::fit_toast(msg, room.saturating_sub(3)), *err);
        } else if keys {
            let [sidebar, quick] = crate::infra::config::host_key_labels();

            right.extend(theme::hints(&format!("{sidebar}: threads · {quick}: quick ")));
        }

        Line::from(right)
    }

    /// The code tab has the keys: the way out first.
    fn focus_footer(&self) -> Option<(&'static str, String)> {
        if self.form_keys() {
            return Some((
                "new thread",
                format!("esc: editor · {}: start · alt+2: full form", crate::ui::keys::SEND_KEY),
            ));
        }

        self.code_footer()
    }

    fn footer_hints<'hint>(
        &'hint self,
        prompt_hints: &'hint [(&'hint str, &'hint str)],
    ) -> Cow<'hint, [(&'hint str, &'hint str)]> {
        if !self.tabs_focus && self.compose.screen == Screen::Pick && self.tab == Tab::Merge {
            return Cow::default();
        }

        if self.threads_popup_open() || self.focus_footer().is_some() {
            return Cow::default();
        }

        if matches!(self.overlays.modal, Some(Modal::Agent(_))) {
            return Cow::Borrowed(&[
                ("↑↓", "field"),
                ("←→", "choice"),
                ("enter", "pick"),
                ("ctrl+s", "save"),
                ("esc", "cancel"),
            ]);
        }

        if self.tabs_focus && self.tab == Tab::Code && self.compose.screen == Screen::Pick {
            return Cow::Borrowed(&[("alt+1 / F1", "editor"), ("←→", "tab"), ("ctrl+c twice", "quit")]);
        }

        if self.tabs_focus {
            return Cow::Borrowed(&[("←→", "tab"), ("↓", "content"), ("ctrl+c twice", "quit")]);
        }

        if self.compose.screen == Screen::Compose {
            return self.compose_footer_hints(prompt_hints).into();
        }

        let agents = self.tab == Tab::Agents && !self.agent_list.afilter_editing;
        if agents {
            return self.agents_footer_hints().into();
        }

        pick_footer_hints(self).into()
    }

    /// The keys that depend on the card under the cursor are last: a cursor step moves 0 hint before them.
    fn agents_footer_hints(&self) -> Vec<(&'static str, &'static str)> {
        let mut hints = vec![("↑↓←→", "move"), ("enter", "edit")];
        let many = self.shown_upgrades().len() > 1;

        let skip = match self.current_agent().and_then(|agent| self.offer(agent)) {
            Some(_) => "skip",
            None => "offer again",
        };

        if many {
            hints.push(("U", "upgrade all"));
        }

        if !self.agent_list.upgraded.is_empty() {
            hints.push(("z", "undo"));
        }

        if self.current_upgrade().is_some() {
            hints.extend([("u", "upgrade"), ("x", skip)]);
        } else if !many {
            hints.extend([("ctrl+f", "search"), ("F1-F4", "tabs")]);
        }

        hints
    }

    fn compose_footer_hints<'hint>(
        &'hint self,
        prompt_hints: &'hint [(&'hint str, &'hint str)],
    ) -> &'hint [(&'hint str, &'hint str)] {
        if self.compose.field == Field::Devices {
            return &[
                (SEND_KEY, "start"),
                ("↑↓", "move"),
                ("space", "run here"),
                ("type", "filter"),
            ];
        }

        if self.compose.field == Field::Agents && self.compose.sidebar.shown() {
            return &[
                (SEND_KEY, "start"),
                ("↑↓", "move"),
                ("space", "pick"),
                ("type", "filter"),
                ("ctrl+.", "sequence"),
            ];
        }

        if self.compose.field == Field::Agents {
            return &[
                (SEND_KEY, "start"),
                ("↑↓←→", "move"),
                ("space", "pick"),
                ("ctrl+.", "sequence"),
                ("enter", "notes"),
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
                &[(SEND_KEY, "start"), ("enter", "pick repo"), ("↑↓", "field")]
            }
            Screen::Compose if self.compose.field == Field::Where => {
                &[(SEND_KEY, "start"), ("enter", "choices"), ("↑↓", "field")]
            }
            Screen::Compose if self.compose.field == Field::Issue => &[
                (SEND_KEY, "start"),
                ("enter", "pick issue"),
                ("⌫", "issue off"),
                ("↑↓", "field"),
            ],
            Screen::Compose if self.compose.field == Field::Opts => {
                &[(SEND_KEY, "start"), ("space", "check / uncheck"), ("↑↓", "box · field")]
            }
            Screen::Compose if self.compose.field == Field::Drafts => &[
                (SEND_KEY, "start"),
                ("←→", "button"),
                ("enter", "press"),
                ("↓", "prompt"),
                ("ctrl+s", "save draft"),
                ("F1-F4", "tabs"),
            ],
            Screen::Compose if self.compose.field == Field::Prompt => prompt_hints,
            Screen::Compose if self.compose.field == Field::Notes => &[
                (SEND_KEY, "start"),
                ("enter", "pick notes"),
                ("⌫", "drop"),
                ("↑↓", "field"),
            ],
            _ => &[
                (SEND_KEY, "start"),
                ("↑↓", "field"),
                ("ctrl+s", "save draft"),
                ("ctrl+.", "actions"),
                ("F1-F4", "tabs"),
                ("ctrl+c twice", "quit"),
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
                frame.render_widget(Paragraph::new(Line::from(theme::hints("enter: close"))), foot);
            }
        }
    }
}

/// An error red, but what still worked (from its `✓` on) in the colour of a success.
fn push_toast(right: &mut Vec<Span<'_>>, msg: &str, err: bool) {
    let failed = if err { msg.find(DONE).unwrap_or(msg.len()) } else { 0 };
    let (failed, done) = msg.split_at(failed);

    right.push(Span::styled(
        failed.to_string(),
        Style::default().fg(theme::pal().error()),
    ));
    right.push(Span::styled(
        format!("{done}   "),
        Style::default().fg(theme::pal().success()),
    ));
}

fn dropdown_footer_hints(app: &App) -> Option<&[(&str, &str)]> {
    match app.compose.screen {
        Screen::Compose if app.repository.where_menu.is_some() || app.issues.menu.is_some() => {
            Some(&[("↑↓", "move"), ("type", "filter"), ("enter", "pick"), ("esc", "close")])
        }
        Screen::Compose
            if app
                .sequence_selection
                .sequence_menu
                .as_ref()
                .is_some_and(|menu| menu.sub.is_some()) =>
        {
            Some(&[("↑↓", "step"), ("enter", "start here"), ("← esc", "sequences")])
        }
        Screen::Compose if app.sequence_selection.sequence_menu.is_some() => Some(&[
            ("↑↓", "sequence"),
            ("enter →", "its steps"),
            ("a-z", "jump"),
            ("0", "no sequence"),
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
            Some(&[("↑↓", "move"), ("enter", "load"), ("d d", "delete"), ("esc", "back")])
        }
        _ => None,
    }
}

fn pick_footer_hints(app: &App) -> &[(&str, &str)] {
    match app.compose.screen {
        Screen::Pick if app.note_list.filter_editing => {
            &[("type", "search"), ("↑↓", "move"), ("enter", "done"), ("esc", "clear")]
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
        Screen::Pick if app.tab == Tab::Code && crate::features::code::live(&app.code_tab.dir) => {
            &[("alt+1 / F1", "editor"), ("F2-F4", "tabs")]
        }
        Screen::Pick if app.tab == Tab::Code => &[("enter", "start the editor"), ("F1-F4", "tabs")],
        Screen::Pick if app.tab == Tab::Settings => app.settings.as_ref().map_or(&[], |settings| settings.help()),
        Screen::Pick if app.tab == Tab::Sequences => app.sequences_help(),
        Screen::Pick if app.agent_list.afilter_editing => {
            &[("type", "search"), ("↑↓", "move"), ("enter", "done"), ("esc", "clear")]
        }
        _ => &[],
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
