//! New models: the hourly look at each login's list, the agents that can go up a version, the upgrade itself.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use super::{Agent, App, Screen, Tab, actions, agents};
use crate::engine::accounts::harness_of_key;
use crate::infra::models::{self, Entry, with_shown};

/// Before what worked, in a toast that starts with what failed.
/// shortcut: found by its text in any red toast, a field of the toast once another error can contain it.
pub(super) const DONE: &str = "✓ ";

const CHECK_EVERY: Duration = Duration::from_hours(1);

impl App {
    /// Each hour: the agents' logins with an old list read it again, in the background.
    pub(super) fn check_models(&mut self) {
        let due = self
            .model_catalog
            .checked
            .is_none_or(|checked| checked.elapsed() >= CHECK_EVERY);

        // the 1st agents may still be loading
        if !due || self.agent_list.agents.is_empty() {
            return;
        }

        self.model_catalog.checked = Some(Instant::now());
        let logins: BTreeSet<String> = self.agent_list.agents.iter().map(Agent::login).collect();

        for login in logins {
            self.ensure_models(&login, false);
        }
    }

    /// LOGIN's new list ENTRY. 1 toast, only when a new model concerns one of the owner's agents.
    pub(super) fn models_read(&mut self, login: &str, entry: Entry) {
        let before = self.newest_models();
        let first = models::show(login, entry).is_none();

        self.find_upgrades();

        let after = self.newest_models();
        let news: BTreeSet<&str> = after
            .iter()
            .zip(&before)
            .filter(|(after, before)| agents::is_newer(before, after))
            .map(|(after, _)| after.as_str())
            .collect();
        if first || news.is_empty() {
            return;
        }

        let noun = if news.len() == 1 { "new model" } else { "new models" };
        let names = news.into_iter().collect::<Vec<_>>().join(", ");

        // on the agents tab the marks say it already
        let elsewhere = self.tab != Tab::Agents || self.compose.screen == Screen::Compose;

        let offered = self.agent_list.agents.iter().any(|agent| {
            self.offer(agent)
                .is_some_and(|to| names.contains(&agents::model_name(to)))
        });

        let hint = if elsewhere && offered {
            " · upgrade: settings → agents"
        } else {
            ""
        };

        self.toast(format!("{noun}: {names}{hint}"), false);
    }

    /// The newest model each agent runs or can go to.
    fn newest_models(&self) -> Vec<String> {
        self.agent_list
            .agents
            .iter()
            .map(|agent| match self.agent_list.upgrades.get(&agent.name) {
                Some(to) => agents::model_name(to),
                None => agents::model_of(agent),
            })
            .collect()
    }

    pub(super) fn find_upgrades(&mut self) {
        self.agent_list.upgrades = with_shown(|lists| {
            let agents = self.agent_list.agents.iter();

            agents
                .filter_map(|agent| Some((agent.name.clone(), newer_model(lists, agent)?)))
                .collect()
        });
    }

    /// The newer version of AGENT's model, unless the owner skipped it.
    pub(super) fn offer(&self, agent: &Agent) -> Option<&String> {
        self.agent_list
            .upgrades
            .get(&agent.name)
            .filter(|to| agent.skip_model.as_ref() != Some(to))
    }

    /// `↑ 5.6` for AGENT's card on the agents tab, where a key acts on it.
    pub(super) fn upgrade_mark(&self, agent: &Agent) -> Option<String> {
        if self.compose.screen == Screen::Compose {
            return None;
        }

        let to = self.offer(agent)?;

        Some(format!("↑ {}", agents::upgrade_label(agent.model.as_deref()?, to)))
    }

    /// The newer version for the agent under the cursor, a skipped one too.
    pub(super) fn current_upgrade(&self) -> Option<&String> {
        self.agent_list.upgrades.get(&self.current_agent()?.name)
    }

    /// The agents in the grid (filter, space) with an offer.
    pub(super) fn shown_upgrades(&self) -> Vec<&Agent> {
        if self.agent_list.upgrades.is_empty() {
            return Vec::new();
        }

        self.avisible()
            .into_iter()
            .flat_map(|(_, group)| group)
            .map(|i| &self.agent_list.agents[i])
            .filter(|agent| self.offer(agent).is_some())
            .collect()
    }

    pub(super) fn upgrade_current(&mut self) {
        let moves = self.current_agent().and_then(|agent| self.upgrade_step(agent));

        self.upgrade(moves.into_iter().collect());
    }

    pub(super) fn upgrade_shown(&mut self) {
        let moves = self
            .shown_upgrades()
            .into_iter()
            .filter_map(|agent| self.upgrade_step(agent))
            .collect();

        self.upgrade(moves);
    }

    fn upgrade_step(&self, agent: &Agent) -> Option<[String; 3]> {
        let to = self.agent_list.upgrades.get(&agent.name)?;

        Some([agent.name.clone(), agent.model.clone()?, to.clone()])
    }

    fn upgrade(&mut self, moves: Vec<[String; 3]>) {
        let done = self.change_models(moves, true);

        if !done.is_empty() {
            self.agent_list.upgraded = done;
        }
    }

    pub(super) fn undo_upgrade(&mut self) {
        let back = std::mem::take(&mut self.agent_list.upgraded)
            .into_iter()
            .map(|[name, from, to]| [name, to, from])
            .collect();

        self.change_models(back, false);
    }

    /// The offer under the cursor off (0 mark, `U` leaves it), or on again.
    pub(super) fn skip_current(&mut self) {
        let Some((agent, to)) = self.current_agent().zip(self.current_upgrade()) else {
            return;
        };

        let (name, model) = (agent.name.clone(), agents::model_name(to));
        let skip = self.offer(agent).cloned();

        let said = if skip.is_some() {
            format!("{name}: {model} skipped")
        } else {
            format!("{name}: {model} offered again")
        };

        match agents::set_skip(&name, skip.clone()) {
            Ok(()) => {
                self.agent_list.agents[self.agent_list.acursor].skip_model = skip;
                self.toast(said, false);
            }
            Err(error) => self.toast(error, true),
        }
    }

    /// Each (agent, its model, the new one) of MOVES; 1 toast for all: what failed, then who is UPGRADED or back on the
    /// old one. Idle sessions follow. Returns the moves done.
    fn change_models(&mut self, moves: Vec<[String; 3]>, upgraded: bool) -> Vec<[String; 3]> {
        let mut said = Vec::new();
        let mut changed = Vec::new();

        for step in moves {
            match self.change_model(&step) {
                Ok(pair) => changed.push((step, pair)),
                Err(error) => said.push(error),
            }
        }

        let (done, changed): (Vec<_>, Vec<_>) = changed.into_iter().unzip();
        let failed = !said.is_empty();

        let mark = if failed { DONE } else { "" };

        said.extend(change_note(&done, upgraded).map(|note| format!("{mark}{note}")));

        if said.is_empty() {
            return done;
        }

        let said = said.join(" · ");

        self.find_upgrades();
        self.toast(said.clone(), failed);

        if !changed.is_empty() {
            actions::restart_changed_agents(self, said, failed, changed);
        }

        done
    }

    /// Agent NAME (before, after) from model FROM to TO.
    fn change_model(&mut self, [name, from, to]: &[String; 3]) -> Result<(Agent, Agent), String> {
        agents::set_model(name, from, to)?;

        let mut listed = self.agent_list.agents.iter_mut();
        let agent = listed
            .find(|agent| agent.name == *name)
            .ok_or_else(|| format!("no agent {name}"))?;
        let old = agent.clone();

        agent.model = Some(to.clone());

        Ok((old, agent.clone()))
    }
}

fn change_note(done: &[[String; 3]], upgraded: bool) -> Option<String> {
    let result = if upgraded { "upgraded" } else { "back on the old model" };

    let text = match done {
        [] => return None,
        [[name, _, to]] if !upgraded => format!("{name}: back on {}", agents::model_name(to)),
        [[name, from, to]] => format!("{name}: {} · was {}", agents::model_name(to), agents::model_name(from)),
        [first, second] => format!("{}, {} {result}", first[0], second[0]),
        many => format!("{} agents {result}", many.len()),
    };

    Some(text)
}

/// The newer version of AGENT's model in its login's list, else its harness's.
fn newer_model(lists: &models::Lists, agent: &Agent) -> Option<String> {
    let login = agent.login();
    let list = lists.get(&login).or_else(|| lists.get(harness_of_key(&login)))?;

    agents::upgrade_of(agent.model.as_deref()?, &list.models)
}

#[cfg(test)]
#[path = "start_screen_agent_upgrades_tests.rs"]
mod tests;
