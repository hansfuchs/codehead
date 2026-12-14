use super::Color;

use super::{Card, Modifier, Span, Style, View, WAVE, chat, theme, title_case};

impl View {
    /// Sidebar card of agent NAME (hell's): sprite, color, the lines right of the sprite (name,
    /// `Claude · Opus 5.5`, effort + status).
    pub(super) fn card(&self, name: &str) -> Card {
        let color = self.color(name);
        let (sprite, effort) = self
            .agents
            .profiles
            .get(name)
            .cloned()
            .unwrap_or_else(|| (crate::domain::sprites::default_for(name).desynced(name), String::new()));
        let tech = card_tech(self, name);
        let badge = card_badge(self, name);
        let status = card_status(self, name, color);
        let status_width = if status.is_empty() { 0 } else { 17 };
        let text_width = [
            name.chars().count(),
            tech.chars().count() + badge.as_ref().map_or(0, |badge| badge.content.chars().count()),
            effort.chars().count() + status_width,
        ]
        .into_iter()
        .max()
        .unwrap_or(0);
        let flow = card_flow(self, name, text_width);
        let mut last = vec![Span::styled(format!("  {effort}"), theme::muted())];
        let mut tech_row = vec![Span::styled(format!("  {tech}"), theme::muted())];

        last.extend(status);
        tech_row.extend(badge);
        let mut side = vec![vec![], card_name(self, name, color), tech_row, last];

        if let Some(flow) = flow {
            side.remove(0);
            side.push(flow);
        }

        let side = decode_card(self, name, color, side);

        Card { sprite, color, side }
    }

    /// Who gets a message now: the agent whose flow waits and the @named agents of the input,
    /// else the lead.
    pub(super) fn recipients(&self) -> Vec<String> {
        let text = self.prompt.input.text();
        let named = crate::engine::host::mentions(&crate::ui::mention::strip_replaces(&text), &self.agents.members);

        if let Some(agent) = self.waiting_agent() {
            return super::gate::wait_recipients(named, agent);
        }

        if named.is_empty() { self.default_to() } else { named }
    }

    /// Who a message without @name goes to: the agents of the owner's last message (still on the
    /// thread), else the lead.
    pub(super) fn default_to(&self) -> Vec<String> {
        let last = self.thread.items.iter().rev().find_map(|item| match item {
            chat::Item::Prompt { from, to, .. } if from == "owner" => Some(
                to.iter()
                    .filter(|agent| self.agents.members.contains(agent))
                    .cloned()
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        });

        match last {
            Some(to) if !to.is_empty() => to,
            _ => self.agents.members.first().cloned().into_iter().collect(),
        }
    }
}

fn decode_card_line(line: Vec<Span<'static>>, reveal: f32, noise: Style, dim: Style) -> Vec<Span<'static>> {
    if reveal <= 0.0 {
        Vec::new()
    } else {
        crate::ui::avatar::decode(line, reveal, noise, dim)
    }
}

fn card_tech(view: &View, name: &str) -> String {
    let agent = view.agents.roster.iter().find(|agent| agent.name == name);
    let model = view
        .thread
        .models
        .get(name)
        .filter(|model| !model.is_empty())
        .map(|model| crate::domain::agents::model_name(model))
        .or_else(|| agent.map(crate::domain::agents::model_of))
        .unwrap_or_default();
    let harness = agent.map_or_default(|agent| title_case(&agent.login()));

    [harness, model]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

/// ` · ⚠ unsandboxed` in yellow: the owner let NAME out of this thread's sandbox (`>sandbox`).
/// A thread of a space with 2+ spaces (wall 7): `⚠ sandbox off · other spaces visible`, also
/// before the owner confirms it.
fn card_badge(view: &View, name: &str) -> Option<Span<'static>> {
    use crate::features::prompt_input::command::SandboxState;

    let state = view
        .prompt
        .command
        .agents
        .iter()
        .find(|row| row.name == name)
        .map(|row| row.state);
    let walled = view.agents.space.is_some() && view.agents.spaces.len() >= 2;
    let out = view.agents.outside.iter().any(|agent| agent == name);

    let text = match state {
        Some(SandboxState::Outside | SandboxState::Unconfirmed) if walled => " · ⚠ sandbox off · other spaces visible",
        _ if out => " · ⚠ unsandboxed",
        _ => return None,
    };

    Some(Span::styled(text, theme::fg(theme::pal().yellow)))
}

fn card_status(view: &View, name: &str, color: Color) -> Vec<Span<'static>> {
    let wave = WAVE[view.tick() % WAVE.len()];

    if view.thread.asks.iter().any(|ask| ask.agent == name) {
        return vec![
            Span::styled("  ● ", theme::fg(theme::pal().attention())),
            Span::styled("waits on you", theme::muted()),
        ];
    }

    let label = if view.thread.scanning.contains(name) {
        "scanning…"
    } else if view.thread.busy.contains(name) {
        "working…"
    } else if view.thread.working(name) {
        "subagents…"
    } else if view.monitors.watches.iter().any(|watch| watch.agent == name) {
        "monitoring…"
    } else {
        return Vec::new();
    };

    vec![
        Span::styled(format!("  {wave} "), Style::default().fg(color)),
        Span::styled(label, theme::muted()),
    ]
}

fn card_name(view: &View, name: &str, color: Color) -> Vec<Span<'static>> {
    let focused = view
        .agents
        .agents_focus
        .as_ref()
        .is_some_and(|focus| view.agents.order.get(focus.at).is_some_and(|agent| agent == name));

    if focused {
        vec![
            Span::raw(" "),
            Span::styled(format!(" {name} "), theme::pill().add_modifier(Modifier::BOLD)),
        ]
    } else {
        vec![Span::styled(
            format!("  {name}"),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        )]
    }
}

fn card_flow(view: &View, name: &str, width: usize) -> Option<Vec<Span<'static>>> {
    let (text, style) = view
        .flowbars
        .iter()
        .find(|flow| flow.agent == name)
        .and_then(crate::features::flows::flow_bar::FlowBar::card_line)?;
    let text = crate::ui::thread_card::fit(&text, width.max(34));

    Some(vec![Span::styled(format!("  {text}"), style)])
}

fn decode_card(view: &View, name: &str, color: Color, side: Vec<Vec<Span<'static>>>) -> Vec<Vec<Span<'static>>> {
    let Some(spawn) = view.agents.spawns.get(name) else {
        return side;
    };

    let reveal = spawn.reveal();
    let noise = Style::default().fg(color);
    let dim = theme::line();

    side.into_iter()
        .map(|line| decode_card_line(line, reveal, noise, dim))
        .collect()
}
