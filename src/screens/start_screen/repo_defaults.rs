//! What a new task of a repo starts with: the flow and the agents of the last start there
//! (`flow-defaults.json`, `agent-defaults.json` in the data dir, by repo).

use serde_json::Value;

use super::{App, state_initialization::first_picks};

const FLOWS: &str = "flow-defaults.json";
const AGENTS: &str = "agent-defaults.json";

fn load(file: &str) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(crate::engine::data_dir().join(file)).ok()?).ok()
}

fn save(file: &str, key: &str, value: Value) {
    let mut all = load(file).unwrap_or_else(|| serde_json::json!({}));

    all[key] = value;
    let _ = crate::engine::write_atomic(&crate::engine::data_dir().join(file), all.to_string().as_bytes());
}

pub(super) fn flow_default_get(key: &str) -> Option<String> {
    load(FLOWS)?[key].as_str().map(String::from)
}

pub(super) fn flow_default_set(key: &str, slug: &str) {
    save(FLOWS, key, Value::from(slug));
}

/// The agents of the last start in repo KEY, the lead first.
fn last_agents(key: &str) -> Vec<String> {
    load(AGENTS)
        .and_then(|all| serde_json::from_value(all[key].clone()).ok())
        .unwrap_or_default()
}

pub(super) fn set_last_agents(key: &str, agents: &[String]) {
    save(AGENTS, key, Value::from(agents));
}

impl App {
    /// The form picks the agents by itself: the ones codehead was started with, else the ones of
    /// the repo's last start, else the only agent there is.
    pub(super) fn pick_last_agents(&mut self) {
        let untouched = self.draft().content() == self.draft_selection.draft_saved;

        self.sync_task_space();

        let last = if self.cfg.picks.is_empty() {
            last_agents(&self.flow_key())
        } else {
            Vec::new()
        };

        self.compose.start.from_last = !last.is_empty();
        self.compose.start.gone.clear();

        if last.is_empty() {
            self.compose.picks = first_picks(&self.cfg.picks, &self.agent_list.agents);
        } else {
            self.set_picks(last, App::agent_here);
        }

        if let Some(at) = self.compose.picks.first().and_then(|lead| self.agent_index(lead)) {
            self.compose.pick_cursor = at;
        }

        self.compose.start.auto_picks.clone_from(&self.compose.picks);

        if untouched {
            self.draft_selection.draft_saved = self.draft().content();
        }
    }

    /// The picks are the form's own: 0 pick of the owner.
    pub(super) fn auto_picked(&self) -> bool {
        self.compose.picks == self.compose.start.auto_picks
    }

    /// The roster came in again (FIRST: for the 1st time): the picks that still exist.
    pub(super) fn keep_picks(&mut self, first: bool) {
        if first && self.auto_picked() {
            return self.pick_last_agents();
        }

        let auto = self.auto_picked();
        let picks = self.compose.picks.clone();

        self.set_picks(picks, |app, name| app.agent_named(name).is_some());

        if auto {
            self.compose.start.auto_picks.clone_from(&self.compose.picks);
        }
    }

    /// The NAMES that pass KEEPS are the picks, the others the form's `gone`. The lead is one of
    /// them: 0 picks (nobody else leads without the owner), the cursor on the next agent.
    pub(super) fn set_picks(&mut self, names: Vec<String>, keeps: fn(&App, &str) -> bool) {
        let lead = names.first().cloned();
        let (mut kept, gone): (Vec<String>, Vec<String>) = names.into_iter().partition(|name| keeps(self, name));

        if lead.is_some_and(|lead| gone.contains(&lead)) {
            let next = kept.first().and_then(|next| self.agent_index(next));

            self.compose.pick_cursor = next.unwrap_or(self.compose.pick_cursor);
            kept.clear();
        }

        self.compose.picks = kept;
        self.compose.start.gone.extend(gone);
    }

    pub(super) fn agent_named(&self, name: &str) -> Option<&crate::domain::agents::Agent> {
        self.agent_list.agents.iter().find(|agent| agent.name == name)
    }

    fn agent_index(&self, name: &str) -> Option<usize> {
        self.agent_list.agents.iter().position(|agent| agent.name == name)
    }

    /// Agent NAME exists and works in the thread's space.
    fn agent_here(&self, name: &str) -> bool {
        self.agent_named(name)
            .is_some_and(|agent| crate::domain::spaces::meet(agent.space.as_deref(), self.thread_space().as_deref()))
    }
}

#[cfg(test)]
#[path = "start_screen_repo_defaults_tests.rs"]
mod tests;
