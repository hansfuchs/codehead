use super::{AGENT_MENU, Frame, KeyCode, KeyEvent, KeyModifiers, Rect, View, json};

/// Columns between a card's sprite and its name.
const NAME_GAP: u16 = 2;

impl View {
    /// Agents of the roster that can replace AGENT: 0 on the thread.
    pub(super) fn replace_candidates(&self) -> Vec<crate::domain::agents::Agent> {
        self.agents
            .roster
            .iter()
            .filter(|agent| !self.agents.members.contains(&agent.name))
            .cloned()
            .collect()
    }

    /// A key while the agents box has the keys.
    pub(super) fn agents_key(&mut self, key: KeyEvent) {
        let Some(mut focus) = self.agents.agents_focus.take() else {
            return;
        };

        let count = self.agents.order.len();
        if count == 0 {
            return;
        }

        focus.at = focus.at.min(count - 1);
        let agent = self.agents.order[focus.at].clone();

        // the replace picker: the agents to take over
        if let Some((cur, off)) = focus.replace {
            agents_key_cands(self, key, focus, agent, cur, off);
            return;
        }

        if !matches!(key.code, KeyCode::Enter | KeyCode::Char('d')) {
            focus.armed = false;
        }

        match key.code {
            KeyCode::Esc => return self.leave_agents(),
            KeyCode::Left | KeyCode::Char('h') => {
                focus.at = (focus.at + count - 1) % count;
                focus.cur = 0;
            }
            KeyCode::Right | KeyCode::Char('l') => {
                focus.at = (focus.at + 1) % count;
                focus.cur = 0;
            }
            KeyCode::Up | KeyCode::Char('k') => focus.cur = focus.cur.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => focus.cur = (focus.cur + 1).min(AGENT_MENU.len() - 1),
            KeyCode::Char('f') => {
                self.open_sequence(&agent, false);
                return;
            }
            // d (row 2) d: remove the agent, as on every list
            KeyCode::Char(pick @ ('1'..='3' | 'd')) => {
                focus.cur = pick.to_digit(10).map_or(1, |digit| digit as usize - 1);
                self.agents.agents_focus = Some(focus);
                return self.agents_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
            }
            KeyCode::Enter => match focus.cur {
                0 => {
                    self.open_sequence(&agent, false);
                    return;
                }
                1 if self.agents.members.len() < 2 => self.toast("the thread's last agent: replace it instead"),
                1 if focus.armed => {
                    self.host("leave", json!({"op": "leave", "agent": agent}));
                    self.toast(format!("{agent} leaves the thread"));
                    return;
                }
                1 => focus.armed = true,
                _ if self.replace_candidates().is_empty() => self.toast("0 other agents · menu → new agent"),
                _ => focus.replace = Some((0, 0)),
            },
            _ => {}
        }

        self.agents.agents_focus = Some(focus);
    }

    /// NEW takes over from OLD: OLD leaves, NEW gets the handoff (and OLD's sequence). OLD mid-turn:
    /// after its turn.
    pub(super) fn replace_agent(&mut self, new: String, old: String) {
        let text = format!("@{new}");

        if self.thread.busy.contains(&old) {
            self.toast(format!(
                "{new} replaces {old} after {old}'s turn · esc: interrupt {old}"
            ));
            self.prompt.queued = Some((new, old, text));
        } else {
            self.run_replace(new, old, &text);
        }
    }

    /// Where the menu of AGENT opens: its name on its card (the menu right above it). 0 card drawn (a narrow or short screen): the prompt.
    pub(super) fn agent_anchor(&self, agent: &str) -> Rect {
        let slot = self
            .agents
            .slots
            .borrow()
            .iter()
            .find(|(name, _)| name == agent)
            .map(|(_, rect)| *rect);

        // the name: the card's 2nd row (a card with a sequence line: its 1st)
        let sequence = self
            .agents
            .sequence_slots
            .borrow()
            .iter()
            .any(|(name, _)| name == agent);
        let above = u16::from(!sequence);

        match slot {
            Some(slot) => Rect {
                x: slot.right() + NAME_GAP,
                y: slot.y + above,
                width: 1,
                height: slot.height.saturating_sub(above),
            },
            None => Rect {
                y: self.layout.input_rect.y.saturating_sub(1),
                height: 1,
                width: 1,
                ..self.layout.input_rect
            },
        }
    }

    /// A click on the card of AGENT: its menu opens (open: closes).
    pub(super) fn click_agent(&mut self, agent: &str) {
        let at = self.agents.order.iter().position(|name| name == agent);
        let open = self.agents.agents_focus.as_ref().map(|focus| focus.at);

        if open.is_some() && open == at {
            self.agents.agents_focus = None;
        } else {
            self.focus_agents(Some(agent));
        }

        self.stream.dirty = true;
    }

    /// A click on a row of the agent's menu: the row runs, as its enter.
    pub(super) fn click_agents_menu(&mut self, at: ratatui::layout::Position) -> bool {
        let row = self
            .agents
            .menu_rows
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|(_, row)| *row);
        let (Some(row), Some(focus)) = (row, self.agents.agents_focus.as_mut()) else {
            return false;
        };

        match focus.replace.as_mut() {
            Some((cur, _)) => *cur = row,
            None => focus.cur = row,
        }

        self.agents_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        self.stream.dirty = true;

        true
    }

    /// The agents box's menu above the highlighted agent's name (or its replace picker). BOUNDS:
    /// the screen.
    pub(super) fn draw_agents_menu(&mut self, frame: &mut Frame, bounds: Rect) {
        self.agents.menu_rows.clear();

        let Some(focus) = self.agents.agents_focus.clone() else {
            return;
        };
        let Some(agent) = self.agents.order.get(focus.at).cloned() else {
            return;
        };

        let anchor = self.agent_anchor(&agent);

        if let Some(cursor) = focus.replace {
            draw_agents_menu_rows(self, frame, bounds, &agent, anchor, cursor);
            return;
        }

        let details = agent_menu_details(self, &agent, &focus);
        let rows: Vec<crate::ui::dropdown::Row> = AGENT_MENU
            .iter()
            .zip(details)
            .map(|(label, detail)| crate::ui::dropdown::Row {
                text: (*label).into(),
                detail,
                now: false,
                marks: Vec::new(),
            })
            .collect();
        let Some(row) = crate::ui::dropdown::place(anchor, 50, rows.len(), bounds, true) else {
            return;
        };

        let (_, drawn) = crate::ui::dropdown::list(
            frame,
            row,
            crate::ui::dropdown::List {
                label: &format!("@{agent}"),
                note: "←→: agent · ↑↓: move · enter: run · esc",
                rows: &rows,
                cursor: focus.cur,
                offset: 0,
                empty: "",
            },
        );

        self.agents.menu_rows = drawn;
    }
}

fn agent_sequence_label(state: &crate::engine::sequences::run::SequenceState) -> String {
    if state.finished {
        format!("{} · finished", state.title)
    } else {
        format!("{} · step {}", state.title, state.node + 1)
    }
}

fn agents_key_cands(
    view: &mut View,
    key: KeyEvent,
    mut focus: super::AgentsFocus,
    agent: String,
    cur: usize,
    off: usize,
) {
    let cands = view.replace_candidates();

    match key.code {
        KeyCode::Esc | KeyCode::Left => focus.replace = None,
        KeyCode::Up | KeyCode::Char('k') => focus.replace = Some((cur.saturating_sub(1), off)),
        KeyCode::Down | KeyCode::Char('j') => {
            focus.replace = Some(((cur + 1).min(cands.len().saturating_sub(1)), off));
        }
        KeyCode::Enter => {
            if let Some(new) = cands.get(cur) {
                view.replace_agent(new.name.clone(), agent);
                return;
            }
        }
        _ => {}
    }

    view.agents.agents_focus = Some(focus);
}

fn agent_menu_details(view: &View, agent: &str, focus: &super::AgentsFocus) -> [String; 3] {
    let sequence = view
        .sequence_bars
        .iter()
        .find(|bar| bar.agent == agent)
        .and_then(|bar| bar.state.as_ref())
        .map(agent_sequence_label);

    [
        sequence.unwrap_or_else(|| "no sequence: pick one".into()),
        if focus.armed {
            format!("d again: remove @{agent}")
        } else {
            "leaves the thread".into()
        },
        "new agent, same sequence".into(),
    ]
}

fn draw_agents_menu_rows(
    view: &mut View,
    frame: &mut Frame<'_>,
    bounds: Rect,
    agent: &str,
    anchor: Rect,
    (cur, off): (usize, usize),
) {
    let rows: Vec<crate::ui::dropdown::Row> = view
        .replace_candidates()
        .iter()
        .map(|candidate| crate::ui::dropdown::Row {
            text: candidate.name.clone(),
            detail: crate::ui::cards::tech(candidate),
            now: false,
            marks: Vec::new(),
        })
        .collect();
    let Some(row) = crate::ui::dropdown::place(anchor, 44, rows.len(), bounds, true) else {
        return;
    };

    let (off, drawn) = crate::ui::dropdown::list(
        frame,
        row,
        crate::ui::dropdown::List {
            label: &format!("replace @{agent} with"),
            note: "↑↓: move · enter: pick · esc: back",
            rows: &rows,
            cursor: cur,
            offset: off,
            empty: "0 other agents",
        },
    );

    view.agents.menu_rows = drawn;

    if let Some(focus) = view.agents.agents_focus.as_mut() {
        focus.replace = Some((cur, off));
    }
}
