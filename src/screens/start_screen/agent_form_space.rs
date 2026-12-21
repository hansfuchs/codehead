//! The agent form's space rows (space, login): with spaces, the subscription follows the space the agent works in.

use super::form_draw::choice_style;
use super::{Agent, AgentForm, F_SPACE, F_SUBSCRIPTION, Line, Span, theme};
use crate::domain::spaces::Space;
use crate::ui::space_filter;

impl AgentForm {
    /// The form's spaces (the start screen's): the new agent starts in the session's pick.
    pub(super) fn with_spaces(mut self, spaces: &[Space]) -> AgentForm {
        self.spaces = spaces.to_vec();

        if self.edit.is_none() {
            self.space = space_filter::pick_in(spaces, false);
        }

        self.orig = self.fingerprint();
        self
    }

    /// FIELD has a row: space with 1+ space, subscription with 2+ of the harness in the space.
    pub(super) fn shows(&self, field: usize) -> bool {
        match field {
            F_SPACE => !self.spaces.is_empty(),
            F_SUBSCRIPTION => self.subscriptions().len() > 1,
            _ => true,
        }
    }

    /// The accounts of the harness in the agent's space (`claude@work` → `work`). Any space: 0.
    pub(super) fn subscriptions(&self) -> Vec<String> {
        let Some(space) = self.picked_space() else {
            return Vec::new();
        };

        let Some(provider) = crate::engine::accounts::provider(&self.harness_name()) else {
            return Vec::new();
        };

        space
            .subscriptions
            .iter()
            .filter_map(|key| key.split_once('@'))
            .filter(|(harness, _)| *harness == provider)
            .map(|(_, account)| account.to_string())
            .collect()
    }

    fn picked_space(&self) -> Option<&Space> {
        let id = self.space.as_deref()?;

        self.spaces.iter().find(|space| space.id == id)
    }

    /// The account of the harness field (`claude@work/opus` → `work`).
    fn account(&self) -> Option<String> {
        self.login().split_once('@').map(|(_, account)| account.to_string())
    }

    /// ←→ on the space row: the spaces, then any space. An account of another space leaves.
    pub(super) fn step_space(&mut self, direction: isize) {
        let mut ids: Vec<Option<String>> = self.spaces.iter().map(|space| Some(space.id.clone())).collect();

        ids.push(None);
        let at = ids.iter().position(|id| *id == self.space).unwrap_or(0);

        self.space
            .clone_from(&ids[(at as isize + direction).rem_euclid(ids.len() as isize) as usize]);

        if self
            .account()
            .is_some_and(|account| !self.subscriptions().contains(&account))
        {
            self.set_harness(&self.harness_name());
        }
    }

    /// The login row's choice: 0 is `first of space`, ACCOUNTS from 1 on. The agent has none of them: 0.
    fn login_choice(&self, accounts: &[String]) -> usize {
        self.account()
            .and_then(|account| accounts.iter().position(|name| *name == account))
            .map_or(0, |at| at + 1)
    }

    /// ←→ on the subscription row: `first of space`, then each account of the harness in the space.
    pub(super) fn step_subscription(&mut self, direction: isize) {
        let accounts = self.subscriptions();
        if accounts.is_empty() {
            return;
        }

        let choices = accounts.len() as isize + 1;
        let next = (self.login_choice(&accounts) as isize + direction).rem_euclid(choices) as usize;

        match next.checked_sub(1) {
            Some(at) => self.set_harness(&format!("{}@{}", self.harness_name(), accounts[at])),
            None => self.set_harness(&self.harness_name()),
        }
    }

    /// The space row: work · personal · any space as the form's other choice rows.
    pub(super) fn space_line(&self, on: bool) -> Line<'static> {
        let mut spans = Vec::new();
        let choices = self
            .spaces
            .iter()
            .map(|space| (Some(space.id.clone()), space.name.clone()))
            .chain(std::iter::once((None, "any space".to_string())));

        for (id, label) in choices {
            spans.push(Span::styled(
                format!(" {label} "),
                choice_style(id == self.space, on, theme::text()),
            ));
        }

        Line::from(spans)
    }

    /// The subscription row: `first of space`, then the harness's subscription keys in the space, the agent's bold.
    pub(super) fn subscription_line(&self, on: bool) -> Line<'static> {
        let accounts = self.subscriptions();
        let chosen = self.login_choice(&accounts);
        let provider = crate::engine::accounts::provider(&self.harness_name()).unwrap_or_default();
        let labels = std::iter::once("first of space".to_string())
            .chain(accounts.iter().map(|account| format!("{provider}@{account}")));
        let mut spans = Vec::new();

        for (i, label) in labels.enumerate() {
            spans.push(Span::styled(
                format!(" {label} "),
                choice_style(i == chosen, on, theme::text()),
            ));
        }

        Line::from(spans)
    }
}

/// The space lines of AGENT (0 spaces: none): where it works, its login per space (yellow: 0 there), its reach.
pub(super) fn space_profile(spaces: &[Space], agent: &Agent) -> Vec<Line<'static>> {
    if spaces.is_empty() {
        return Vec::new();
    }

    let own = agent.space.as_deref();

    let name_of = |id: &str| {
        spaces
            .iter()
            .find(|space| space.id == id)
            .map_or(id, |space| &space.name)
            .to_string()
    };

    let mut out = vec![key_line(
        "space",
        own.map_or_else(|| "any space".into(), name_of),
        theme::text(),
    )];

    for (i, space) in spaces
        .iter()
        .filter(|space| own.is_none_or(|id| id == space.id))
        .enumerate()
    {
        let (value, style) = match crate::engine::accounts::in_space(&agent.harness, agent.account.as_deref(), space) {
            Ok(account) => (
                format!(
                    "{} · {}",
                    space.name,
                    crate::engine::accounts::label(&crate::engine::accounts::key(&agent.harness, account.as_deref()))
                ),
                theme::text(),
            ),
            Err(_) => (
                format!("{} · 0 {} subscription", space.name, agent.harness),
                theme::fg(theme::pal().yellow),
            ),
        };

        out.push(key_line(if i == 0 { "runs on" } else { "" }, value, style));
    }

    let reaches = own.map_or_else(
        || "every space".into(),
        |id| format!("{} · threads of 0 space", name_of(id)),
    );

    out.push(key_line("reaches", reaches, theme::text()));

    out
}

fn key_line(key: &str, value: String, style: ratatui::style::Style) -> Line<'static> {
    Line::from(vec![
        Span::styled(format!("{key:<9}"), theme::muted()),
        Span::styled(value, style),
    ])
}

#[cfg(test)]
#[path = "start_screen_agent_form_space_tests.rs"]
pub(crate) mod tests;
