use super::{
    App, Constraint, Field, Frame, Layout, Modal, Outcome, Paragraph, Rect, Regions, Screen, Style, Tab,
    draw_agent_filter, draw_note_filter, draw_preview, draw_preview_selection, theme, worktree_of,
};

impl App {
    pub(crate) fn draw(&mut self, frame: &mut Frame) {
        self.preview.regions = Regions::default();
        self.agent_list.space_pills = crate::ui::space_filter::Pills::default();
        let area = frame.area();

        frame.render_widget(Paragraph::new("").style(theme::text()), area);

        // the threads sidebar from the top, the header right of it (as in a thread)
        let right = self.draw_threads_sidebar(frame, area);
        let [header, _, body, footer] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(1),
            Constraint::Length(1),
        ])
        .areas(right);
        let body = Rect {
            x: body.x + 1,
            width: body.width.saturating_sub(2),
            ..body
        };

        if self.thread_list.sidebar.covers() {
            self.draw_footer(frame, footer);
        } else {
            self.draw_content(frame, [header, body, footer]);
        }

        if self.thread_list.sidebar.shown() {
            self.thread_list.tlist.draw_over(frame, area);
        }

        self.draw_modal(frame, area);

        // the context menu: above / below the field in focus (the task), right of the list (a
        // list tab), never over the cursor's row
        draw_overlays(self, frame, area);

        self.preview.last_frame.clone_from(frame.buffer_mut());

        if let Some(rect) = self.hover_rect() {
            theme::hover(frame.buffer_mut(), rect);
        }
    }

    fn draw_content(&mut self, frame: &mut Frame, [header, body, footer]: [Rect; 3]) {
        let area = frame.area();

        self.draw_header(frame, header);

        let agent_screen = matches!(self.overlays.modal, Some(Modal::Agent(_)));

        match self.compose.screen {
            _ if agent_screen => self.draw_agent_screen(frame, body),
            Screen::Pick => self.draw_pick(frame, body),
            Screen::Compose => self.draw_compose(frame, body),
        }

        self.draw_footer(frame, footer);

        // @ dropdown: after the screen, over every row of it (modals go on top)
        if self.mention_on() {
            let avoid = self.compose.prompt.area();
            let reach = self.mention_agents();

            self.compose
                .mention
                .render(frame, &self.compose.prompt, &reach, area, avoid);

            self.compose.command.render(frame, &self.compose.prompt, area, avoid);
            self.compose.shortcuts.render(frame, &self.compose.prompt, area, avoid);
            self.compose.paths.render(frame, &self.compose.prompt, area, avoid);
            let open = self.compose.shortcuts.is_open(&self.compose.prompt);

            crate::ui::shortcuts::render_popup(
                frame,
                &self.compose.prompt,
                self.preview.hover,
                self.compose.field == Field::Prompt,
                area,
                open,
            );
        } else {
            self.compose.shortcuts.hide();
        }

        if self.compose.screen == Screen::Compose && !agent_screen {
            draw_anchor(self, frame, area, body);
        }
    }

    /// A key / click of the notifications dropdown: a jump opens the thread at the note's event.
    pub(super) fn notes_pick(&mut self, pick: crate::features::notifications::Pick) {
        use crate::features::notifications::Pick;

        match pick {
            Pick::Stay => {}
            Pick::Close => self.overlays.notes_panel = None,
            Pick::Jump(note) => {
                jump_to_note(self, &note);
            }
        }
    }

    pub(super) fn draw_pick(&mut self, frame: &mut Frame, area: Rect) {
        self.merge_area = Rect::default();

        if self.tab == Tab::Merge {
            self.merge_area = area;
            self.merge_tab.draw(frame, area, !self.tabs_focus);
            return;
        }

        self.sub_area = Rect::default();
        self.code_tab.area = Rect::default();

        if self.tab == Tab::Code {
            self.draw_code_tab(frame, area);
            return;
        }

        if self.tab == Tab::Flows {
            self.draw_flows_sub(frame, area);
            return;
        }

        if self.tab == Tab::Settings {
            draw_pick_settings(self, frame, area);
            return;
        }

        let agents = (self.tab == Tab::Agents).then(|| self.draw_agents_sub(frame, area));
        let Some(mut area) = agents.unwrap_or(Some(area)) else {
            return;
        };

        draw_note_filter(self, frame, &mut area);

        draw_agent_filter(self, frame, &mut area);

        let (list, inner) = draw_preview(self, frame, area);

        // the preview's selection: gone once the preview shows something else
        draw_preview_selection(self, frame, inner);

        match self.tab {
            Tab::Notes => self.draw_notes(frame, list),
            Tab::Agents | Tab::New => self.draw_agents(frame, list),
            Tab::Settings | Tab::Merge | Tab::Flows | Tab::Code => {}
        }
    }

    pub(super) fn row_style(&self, highlighted: bool) -> Style {
        match (
            highlighted,
            self.tabs_focus || self.note_list.filter_editing || self.thread_list.tlist.filtering,
        ) {
            (true, false) => theme::pill(),
            (true, true) => theme::panel(),
            _ => Style::default(),
        }
    }
}

pub(super) fn draw_overlays(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    let place = if app.compose.screen == Screen::Compose {
        context_menu_place(app, area)
    } else if app.preview.regions.list.width > 0 {
        crate::ui::context_menu::Place::Beside(app.preview.regions.list, app.preview.regions.list.y)
    } else {
        crate::ui::context_menu::Place::At(Rect {
            y: area.y + 2,
            height: 1,
            ..area
        })
    };

    if let Some(ctx) = app.overlays.ctx.as_mut() {
        ctx.render(frame, place, area);
    }

    if let Some(menu) = app.overlays.menu.as_mut() {
        menu.render(frame, area);
    }

    if let Some(panel) = app.overlays.notes_panel.as_mut() {
        panel.draw(frame, area);
    }
}

pub(super) fn context_menu_place(app: &mut App, area: Rect) -> crate::ui::context_menu::Place {
    // an agent card in the sidebar: the menu right of the sidebar, at the card
    let sidebar = &app.compose.sidebar;
    let card = sidebar
        .regions
        .agents
        .iter()
        .find(|(_, i)| *i == app.compose.pick_cursor)
        .map(|(card, _)| *card);
    if app.compose.field == Field::Agents
        && sidebar.shown()
        && let Some(card) = card
    {
        return crate::ui::context_menu::Place::Beside(sidebar.rect, card.y);
    }

    let field = match app.compose.field {
        Field::Agents => app.preview.regions.task_agents,
        Field::Notes => app.preview.regions.notes_label,
        Field::Where => app.preview.regions.where_row,
        Field::Repo => app.preview.regions.repo_row,
        Field::Drafts => app.preview.regions.drafts,
        _ => Rect::default(),
    };

    crate::ui::context_menu::Place::At(if field.height == 0 {
        Rect {
            y: area.y + 2,
            height: 1,
            ..area
        }
    } else {
        Rect { height: 1, ..field }
    })
}

pub(super) fn draw_anchor(app: &mut App, frame: &mut Frame<'_>, area: Rect, body: Rect) {
    app.draw_drafts(frame, area);
    app.draw_where_menu(frame, area);
    app.draw_issue_menu(frame, area);

    if let Some(panel) = app.task_access.panel.as_mut() {
        panel.draw(frame, area);
    }

    app.draw_flow_menu(frame, area);
    app.draw_flow_switch(frame, area);
    let anchor = app.preview.regions.repo_chip;

    if let Some(picker) = app.repository.repo_pick.as_mut() {
        app.preview.regions.repo_pick = picker.draw(frame, anchor, body).unwrap_or_default();
    }
}

pub(super) fn jump_to_note(app: &mut App, note: &crate::domain::notifications::Note) {
    app.overlays.notes_panel = None;
    crate::domain::search::jump_to(&note.thread, note.ts);

    if !note.comment.is_empty() {
        crate::domain::changes::threads::jump_to(&note.thread, &note.comment);
    }

    app.outcome = Some(Outcome::Resume(Box::new(worktree_of(&note.card()))));
}

pub(super) fn draw_pick_settings(app: &mut App, frame: &mut Frame<'_>, area: Rect) {
    if let Some(settings) = &mut app.settings {
        settings.set_repo(app.cfg.repo.as_deref());
        settings.draw(frame, area, !app.tabs_focus);
    }
}

pub(super) fn draw_thread_list(app: &mut App, frame: &mut Frame<'_>, list: Rect) {
    let tick = crate::domain::motion::frame(crate::engine::now_ms().into(), crate::ui::thread_card::WAVE_MS);

    app.thread_list.tlist.draw(frame, list, tick);

    // worktrees / claude: this screen's rows in the list's place
    if !app.thread_list.tlist.view.cards() {
        let rows = app.thread_list.tlist.list;

        app.draw_threads(frame, rows);
        app.thread_list
            .threads_fx
            .apply(frame, rows, app.thread_list.threads_version);
    }
}
