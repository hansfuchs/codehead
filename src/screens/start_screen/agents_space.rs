//! The row `space` of the agents tab, under its filter: all · each space · any space (the
//! agents of 0 space). ←→ step the session's pick (`ui::space_filter`), shared with the
//! threads and merge tabs; only shown with 1+ space.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};

use super::{App, KeyCode, KeyEvent, Tab};
use crate::ui::space_filter;

impl App {
    /// The agents tab shows the row: 1+ space.
    pub(super) fn agent_space_shown(&self) -> bool {
        self.tab == Tab::Agents && !self.task_space.spaces.is_empty()
    }

    /// The agents tab: the cards and their filter have the keys.
    pub(super) fn agent_cards_keys(&self) -> bool {
        !self.tabs_focus && !self.agent_list.space_focus && !self.settings_bar() && !self.sidebar_keys()
    }

    /// The row's choices, counted over the agents the filter keeps.
    fn agent_space_choices(&self) -> Vec<space_filter::Choice> {
        let query = self.agent_list.afilter.as_deref().unwrap_or("").trim().to_lowercase();
        let items: Vec<Option<&str>> = self
            .agent_list
            .agents
            .iter()
            .filter(|agent| crate::ui::cards::matches(agent, &query))
            .map(|agent| agent.space.as_deref())
            .collect();

        space_filter::choices(&self.task_space.spaces, &items, true)
    }

    /// ↑ from the 1st card: the row, else the tabs.
    pub(super) fn agents_up_from_top(&mut self) {
        if self.agent_space_shown() {
            self.agent_list.space_focus = true;
        } else {
            self.tabs_focus = true;
        }
    }

    /// The keys on the row: ←→ the pick (the cursor on the 1st agent it keeps), ↑ the tabs,
    /// ↓ / enter the cards. A letter: the filter's.
    pub(super) fn agent_space_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up => {
                self.agent_list.space_focus = false;
                self.tabs_focus = true;
            }
            KeyCode::Down | KeyCode::Enter => self.agent_list.space_focus = false,
            KeyCode::Left | KeyCode::Right => {
                space_filter::step(&self.agent_space_choices(), space_filter::direction(key.code));
                self.agents_to_top();
            }
            KeyCode::Esc => {}
            _ => {
                self.agent_list.space_focus = false;
                self.agents_key(key);
            }
        }
    }

    /// A click at AT on a space: the pick, the row has the keys. True: a space was hit.
    pub(super) fn agent_space_click(&mut self, at: Position) -> bool {
        if !self.agent_space_shown() || !self.agent_list.space_pills.click(at) {
            return false;
        }

        self.tabs_focus = false;
        self.agent_list.space_focus = true;
        self.agents_to_top();

        true
    }

    /// A new pick: the cursor on the 1st agent it keeps.
    fn agents_to_top(&mut self) {
        self.agent_list.aoffset = 0;
        self.agent_list.acursor = self.first_visible_agent().unwrap_or(self.agent_list.acursor);
    }

    /// The 1st agent card the filters keep.
    fn first_visible_agent(&self) -> Option<usize> {
        self.avisible().iter().flat_map(|(_, group)| group).next().copied()
    }

    pub(super) fn draw_agent_space_row(&mut self, frame: &mut Frame, row: Rect) {
        let choices = self.agent_space_choices();

        self.agent_list.space_pills =
            space_filter::draw(frame.buffer_mut(), row, &choices, self.agent_list.space_focus);
    }
}

#[cfg(test)]
#[path = "start_screen_agents_space_tests.rs"]
pub(crate) mod tests;
