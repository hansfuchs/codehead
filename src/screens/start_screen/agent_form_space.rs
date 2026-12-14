//! The agent form's space rows: `space` (the space the agent works in, 1+ space) and
//! `login` (the account of its harness in that space, 2+ there). The harness list has 0
//! `@account` rows with spaces: the subscription follows the space. The profile sidebar's lines
//! `runs on` (per space: yellow on 0 subscription) and `reaches`.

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

    /// The login row's chosen choice among `first of space` (0) and ACCOUNTS (1 on): the agent's
    /// account, else `first of space`.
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

    /// The space row: work · personal · any space as the form's other `‹ ›` rows, each `▪` in its
    /// space's color.
    pub(super) fn space_line(&self, on: bool) -> Line<'static> {
        let mut spans = vec![Span::styled(if on { "‹" } else { " " }, theme::accent())];
        let choices = self
            .spaces
            .iter()
            .map(|space| (Some(space.id.clone()), space.name.clone(), Some(&space.color)))
            .chain(std::iter::once((None, "any space".to_string(), None)));

        for (id, label, color) in choices {
            let style = choice_style(id == self.space, on, theme::text());

            let mark = color.map(|color| space_filter::mark_style(style, space_filter::color(color), false));

            spans.push(Span::styled(" ", style));
            spans.extend(mark.map(|mark| Span::styled("▪ ", mark)));
            spans.push(Span::styled(format!("{label} "), style));
        }

        spans.push(Span::styled(if on { "›" } else { "" }, theme::accent()));
        Line::from(spans)
    }

    /// The subscription row: `first of space`, then the subscription keys of the harness in the
    /// space as the settings table names them (`claude@work`), the agent's bold.
    pub(super) fn subscription_line(&self, on: bool) -> Line<'static> {
        let accounts = self.subscriptions();
        let chosen = self.login_choice(&accounts);
        let provider = crate::engine::accounts::provider(&self.harness_name()).unwrap_or_default();
        let labels = std::iter::once("first of space".to_string())
            .chain(accounts.iter().map(|account| format!("{provider}@{account}")));
        let mut spans = vec![Span::styled(if on { "‹" } else { " " }, theme::accent())];

        for (i, label) in labels.enumerate() {
            spans.push(Span::styled(
                format!(" {label} "),
                choice_style(i == chosen, on, theme::text()),
            ));
        }

        spans.push(Span::styled(if on { "›" } else { "" }, theme::accent()));

        Line::from(spans)
    }
}

/// The profile's space lines of AGENT (0 spaces: none): its space, the login it runs on in each
/// space it works in (yellow: 0 subscription of its harness there), the threads it reaches.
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
