use super::{App, Field, Frame, KeyCode, KeyEvent, KeyModifiers, Rect, dropdown};

impl App {
    /// shift+←→ on a sidebar agent (←→: in and out of the sidebar): its next / previous sequence,
    /// picked at once; its steps show below the card. While they show: enter / esc close them
    /// (0 other effect), any other key (tab too) closes them and goes on. True: the key was the
    /// switch's.
    pub(super) fn sequence_switch_key(&mut self, key: KeyEvent) -> bool {
        let shown = self.sequence_selection.sequence_switch.take().is_some();

        let step = match key.code {
            KeyCode::Left => self.sequence_selection.sequence_lib.sequences.len(),
            KeyCode::Right => 1,
            KeyCode::Enter | KeyCode::Esc => return shown,
            _ => return false,
        };

        if self.compose.field != Field::Agents || !self.compose.sidebar.shown() || key.modifiers != KeyModifiers::SHIFT
        {
            return false;
        }

        let Some(agent) = self
            .agent_list
            .agents
            .get(self.compose.pick_cursor)
            .map(|card| card.name.clone())
        else {
            return false;
        };

        let count = self.sequence_selection.sequence_lib.sequences.len() + 1;
        let next = (self.sequence_at(&agent).0 + step) % count;

        self.pick_sequence_for(agent.clone(), next, 0);
        self.sequence_selection.sequence_switch = Some(agent);

        true
    }

    /// The switched sequence's steps: a dropdown below the agent's sidebar card.
    pub(super) fn draw_sequence_switch(&mut self, frame: &mut Frame<'_>, area: Rect) {
        let Some(agent) = self.sequence_selection.sequence_switch.clone() else {
            return;
        };

        let card = self
            .compose
            .sidebar
            .regions
            .agents
            .iter()
            .find(|(_, i)| self.agent_list.agents.get(*i).is_some_and(|card| card.name == agent))
            .map(|(card, _)| *card);
        let Some(card) = card else {
            return;
        };

        let (sequence, _) = self.sequence_at(&agent);
        let name = sequence
            .checked_sub(1)
            .and_then(|i| self.sequence_selection.sequence_lib.sequences.get(i))
            .map_or_else(|| "no sequence".to_owned(), |sequence| sequence.name.clone());
        let rows: Vec<dropdown::Row> = self
            .sequence_steps(sequence)
            .into_iter()
            .map(|step| dropdown::Row {
                text: step.title,
                detail: if step.check.is_empty() {
                    String::new()
                } else {
                    "✓ checks".into()
                },
                ..Default::default()
            })
            .collect();
        let width = card.width.max(36);
        let Some(place) = dropdown::place(card, width, rows.len(), area, false) else {
            return;
        };

        let label = format!("sequence: {name}");
        let list = dropdown::List {
            label: &label,
            note: "shift+←→ sequence",
            rows: &rows,
            cursor: 0,
            offset: 0,
            empty: "free-form: 0 steps",
        };

        let _ = dropdown::list_in(frame, place, list, true);
    }
}
