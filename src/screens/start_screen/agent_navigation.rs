use super::{App, Field, Pasted, Screen, agents, tilde};

impl App {
    /// Notes filter input → FILTER (list rebuilt, cursor to the top; 0 text: the folder tree).
    pub(super) fn sync_filter(&mut self) {
        let query = self.note_list.filter_ta.text();

        if self.note_list.filter.as_deref().unwrap_or_default() != query {
            self.note_list.filter = (!query.is_empty()).then_some(query);
            self.note_list.cursor = 0;
            self.rebuild();
        }
    }

    /// Agents filter input → AFILTER (cursor to the top).
    pub(super) fn sync_afilter(&mut self) {
        let query = self.agent_list.afilter_ta.text();

        if self.agent_list.afilter.as_deref() != Some(query.as_str()) {
            set_agent_filter(self, query);
        }
    }

    /// Agents by harness (groups and agents A→Z) that match the filter. The agents tab: also the
    /// space row's pick; the new thread: the agents the thread's space reaches.
    pub(super) fn avisible(&self) -> Vec<(String, Vec<usize>)> {
        self.agents_matching(if self.compose.screen == Screen::Compose {
            &self.compose.sidebar.agent_filter
        } else {
            self.agent_list.afilter.as_deref().unwrap_or("")
        })
    }

    /// [`App::avisible`] with QUERY as the filter.
    pub(super) fn agents_matching(&self, query: &str) -> Vec<(String, Vec<usize>)> {
        let compose = self.compose.screen == Screen::Compose;
        let space = self.thread_space();
        let pick = crate::ui::space_filter::pick_in(&self.task_space.spaces, true);

        crate::ui::cards::groups(&self.agent_list.agents, |agent| {
            reaches(compose, agent.space.as_deref(), space.as_deref(), pick.as_deref())
                && crate::ui::cards::matches(agent, query)
        })
    }

    /// Agents tab: the card in direction (DX, DY) of the cursor card. ↑ from the top row: None.
    pub(super) fn agent_step(&self, dx: isize, dy: isize) -> Option<usize> {
        Self::grid_step(&self.agent_list.aplace, self.agent_list.acursor, dx, dy)
    }

    pub(super) fn grid_step(places: &[(usize, u16, usize)], cursor: usize, dx: isize, dy: isize) -> Option<usize> {
        let at = places.iter().position(|&(i, _, _)| i == cursor)?;
        let (_, x, y) = places[at];

        if dx != 0 {
            let to = at as isize + dx;

            return (0..places.len() as isize).contains(&to).then(|| places[to as usize].0);
        }

        let rows = places
            .iter()
            .map(|&(_, _, row)| row)
            .filter(|&row| if dy < 0 { row < y } else { row > y });
        let row = if dy < 0 { rows.max()? } else { rows.min()? };

        places
            .iter()
            .filter(|&&(_, _, card_row)| card_row == row)
            .min_by_key(|&&(_, cx, _)| cx.abs_diff(x))
            .map(|&(i, _, _)| i)
    }

    /// The prompt has the keys: the @ dropdown can be up.
    pub(super) fn mention_on(&self) -> bool {
        self.overlays.modal.is_none()
            && self.compose.screen == Screen::Compose
            && !self.tabs_focus
            && self.compose.field == Field::Prompt
    }

    /// The agents of the @ list: those the space of the new thread reaches. Also the space of
    /// the `>` threads list.
    pub(super) fn mention_agents(&mut self) -> Vec<crate::domain::agents::Agent> {
        self.sync_task_space();
        let space = self.thread_space();

        self.compose.command.space.clone_from(&space);
        self.agent_list
            .agents
            .iter()
            .filter(|agent| crate::domain::spaces::meet(agent.space.as_deref(), space.as_deref()))
            .cloned()
            .collect()
    }

    /// Agents for the @ dropdown: name + color.
    pub(super) fn agent_names(&self) -> Vec<(String, ratatui::style::Color)> {
        self.agent_list
            .agents
            .iter()
            .map(|agent| (agent.name.clone(), agents::color(agent.color.as_deref())))
            .collect()
    }

    /// A paste for the prompt: text in, a file → its marker in, the file listed in the message.
    pub(super) fn paste_prompt(&mut self, pasted: Pasted) {
        self.compose.field = Field::Prompt;

        match pasted {
            Pasted::Text(text) => self.compose.prompt.paste(&text),
            Pasted::File { path, marker } => {
                self.compose.prompt.insert(&marker.clone());
                self.toast(format!("{marker}: {}", tilde(&path)), false);
                self.compose.files.push((marker, path));
            }
            Pasted::Nothing => self.toast("clipboard: 0 image, 0 text", true),
        }
    }
}

fn set_agent_filter(app: &mut App, query: String) {
    app.agent_list.afilter = Some(query);

    if let Some(&first) = app.avisible().first().and_then(|(_, group)| group.first()) {
        app.agent_list.acursor = first;
    }

    app.agent_list.aoffset = 0;
}

/// An agent of `agent_space` shows: on the new thread (COMPOSE) the thread's SPACE reaches it, on
/// the agents tab it passes the space row's PICK.
fn reaches(compose: bool, agent_space: Option<&str>, space: Option<&str>, pick: Option<&str>) -> bool {
    if compose {
        crate::domain::spaces::meet(agent_space, space)
    } else {
        crate::ui::space_filter::passes(pick, agent_space)
    }
}
