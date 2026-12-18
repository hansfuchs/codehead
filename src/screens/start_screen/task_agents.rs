//! The form's section "agents": cards where all of them fit, else names, with the typed filter.

use super::{
    App, Field, Frame, KeyCode, KeyEvent, Modifier, Paragraph, Rect, Span, Style, UnicodeWidthStr, agents, theme,
};

/// `EVA leads, DMON joins` for AGENTS in pick order. None: 0 agents.
pub(super) fn who_leads(agents: &[&str]) -> Option<String> {
    let (lead, joiners) = agents.split_first()?;

    Some(match joiners {
        [] => format!("{lead} leads"),
        [joiner] => format!("{lead} leads, {joiner} joins"),
        _ => format!("{lead} leads, {} join", joiners.join(", ")),
    })
}

impl App {
    /// The section's title: who works on the task, in which role.
    pub(super) fn agents_title(&self, focused: bool) -> String {
        let names: Vec<&str> = self.task_agents().iter().map(|agent| agent.name.as_str()).collect();
        let who = who_leads(&names).unwrap_or_else(|| "0 picked".into());
        let mut title = format!("agents · {who}");

        if self.compose.start.from_last && self.auto_picked() && !names.is_empty() {
            let repo = self
                .repository
                .repo
                .as_ref()
                .map_or("this repo", |repo| repo.name.as_str());

            title.push_str(" · as last time in ");
            title.push_str(repo);
        }

        if focused {
            title.push_str(" · space: pick · ctrl+.: new agent");
        }

        title
    }

    /// The form's title: with a filter, what is typed and how many agents match.
    fn form_agents_title(&self, focused: bool) -> String {
        let filter = &self.compose.sidebar.agent_filter;
        if filter.is_empty() {
            return self.agents_title(focused);
        }

        let all: usize = self.agents_matching("").iter().map(|(_, group)| group.len()).sum();
        let keys = if focused { " · space: pick · esc: clear" } else { "" };

        format!("agents › {filter}  {} of {all}{keys}", self.shown_agents().len())
    }

    /// The section's rows in a form of WIDTH with AVAILABLE rows for it. The filter leaves them
    /// as they are: the form stays still while the owner types.
    pub(super) fn task_agent_height(&self, width: u16, available: u16) -> u16 {
        // a wide screen: the agents in the sidebar, 0 rows of the form
        if self.compose.sidebar.shown() {
            return 0;
        }

        let cards = self.all_cards_height(width);

        let rows = if cards <= usize::from(available) {
            cards
        } else {
            let names = self.name_places(&self.agents_matching(""), width);

            names
                .last()
                .map_or(1, |&(_, _, row)| row + 1)
                .min(usize::from(available))
        };

        rows.max(1) as u16
    }

    fn all_cards_height(&self, width: u16) -> usize {
        self.grid_of(&self.agents_matching(""), width).height
    }

    /// GROUPS as names in rows of WIDTH: (agent, x, row).
    fn name_places(&self, groups: &[(String, Vec<usize>)], width: u16) -> Vec<(usize, u16, usize)> {
        let (mut next, mut row) = (0, 0);

        let place = |&i: &usize| {
            let cell = self.name_cell(i).width() as u16;
            let full = next > 0 && next + cell > width;
            let x = next * u16::from(!full);

            row += usize::from(full);
            next = x + cell + 1;

            (i, x, row)
        };

        groups.iter().flat_map(|(_, group)| group).map(place).collect()
    }

    /// ` EVA 1 `: the name, the pick order with 2 or more picks.
    fn name_cell(&self, i: usize) -> String {
        let name = &self.agent_list.agents[i].name;

        match self.compose.picks.iter().position(|pick| pick == name) {
            Some(order) if self.compose.picks.len() > 1 => format!(" {name} {} ", order + 1),
            _ => format!(" {name} "),
        }
    }

    pub(super) fn draw_task_agents(&mut self, frame: &mut Frame<'_>, label: Rect, area: Rect) {
        // a wide screen: the agents in the sidebar
        if self.compose.sidebar.shown() {
            self.preview.regions.task_agents = Rect::default();
            return;
        }

        let focused = self.compose.field == Field::Agents;
        let title = self.form_agents_title(focused);
        let title = theme::fit_hints(&title, label.width.saturating_sub(1));

        frame.render_widget(super::compose_draw::field_label(title, focused), label);
        self.preview.regions.task_agents = area;

        let places = self.name_places(&self.avisible(), area.width);

        if places.is_empty() || self.all_cards_height(area.width) <= usize::from(area.height) {
            self.draw_agent_grid(frame, area, true);
        } else {
            self.draw_agent_names(frame, area, places, focused);
        }
    }

    /// The agents at PLACES as names, the cursor's row in view.
    fn draw_agent_names(&mut self, frame: &mut Frame<'_>, area: Rect, places: Vec<(usize, u16, usize)>, focused: bool) {
        let &(cursor, _, at) = places
            .iter()
            .find(|&&(i, _, _)| i == self.compose.pick_cursor)
            .unwrap_or(&places[0]);
        let view = usize::from(area.height).max(1);
        let first = self.compose.pick_offset.clamp((at + 1).saturating_sub(view), at);

        self.compose.pick_cursor = cursor;
        self.compose.pick_offset = first;
        self.preview.regions.menu_rows.clear();

        for &(i, x, row) in places
            .iter()
            .filter(|&&(_, _, row)| (first..first + view).contains(&row))
        {
            let cell = self.name_cell(i);
            let rect = Rect {
                x: area.x + x,
                y: area.y + (row - first) as u16,
                width: (cell.width() as u16).min(area.width.saturating_sub(x)),
                height: 1,
            };

            frame.render_widget(
                Paragraph::new(Span::styled(cell, self.name_style(i, focused && i == cursor))),
                rect,
            );
            self.preview.regions.menu_rows.push((rect, i));
        }

        self.compose.pick_places = places;
    }

    /// Like a card: the cursor the accent pill, a pick on a tint of the agent's color.
    fn name_style(&self, i: usize, cursor: bool) -> Style {
        let agent = &self.agent_list.agents[i];
        let color = agents::color(agent.color.as_deref());

        if cursor {
            theme::pill().add_modifier(Modifier::BOLD)
        } else if self.compose.picks.contains(&agent.name) {
            Style::default()
                .fg(color)
                .bg(theme::tint(color, theme::pal().base, 0.24))
                .add_modifier(Modifier::BOLD)
        } else {
            theme::muted()
        }
    }

    /// ← → ↑ ↓ on the form's agents; ↑ ↓ past the ends: the next field. True: KEY was an arrow.
    pub(super) fn agent_grid_key(&mut self, key: KeyEvent) -> bool {
        let (dx, dy) = match key.code {
            KeyCode::Left => (-1, 0),
            KeyCode::Right => (1, 0),
            KeyCode::Up => (0, -1),
            KeyCode::Down => (0, 1),
            _ => return false,
        };

        if let Some(i) = App::grid_step(&self.compose.pick_places, self.compose.pick_cursor, dx, dy) {
            self.compose.pick_cursor = i;
        } else if dy != 0 {
            self.go_field(dy);
        }

        true
    }
}
