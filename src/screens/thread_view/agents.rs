use super::Rect;

use super::{Color, Frame, HashSet, View, chat, effort_label, store, theme};

impl View {
    /// The changes view's agents (the comment modal's `@` dropdown, its mentions).
    pub(super) fn changes_agents(&mut self) {
        self.panes.changes.agents = self.agents.roster.clone();
        self.panes.changes.members = self.agents.members.clone();
    }

    /// The agents (each 5 s, join, leave): the stream redraws only when its inputs changed.
    pub(super) fn set_roster(&mut self, roster: Vec<crate::domain::agents::Agent>) {
        let colors: chat::Colors = roster
            .iter()
            .map(|agent| (agent.name.clone(), crate::domain::agents::color(agent.color.as_deref())))
            .collect();

        // the usage key (`claude@work`): limits and their fallbacks count per account
        let harness_of: Vec<(String, String)> = roster
            .iter()
            .map(|agent| {
                let key = agent.login();

                (agent.name.clone(), key)
            })
            .collect();

        let models: Vec<(String, String)> = roster
            .iter()
            .map(|agent| (agent.name.clone(), agent.harness_model()))
            .collect();

        if colors != self.agents.colors || models != self.agents.models {
            self.stream.dirty = true;
        }

        self.agents.colors = colors;
        self.agents.harness_of = harness_of;
        self.agents.models = models;
        self.agents.names = roster
            .iter()
            .map(|agent| (agent.name.clone(), crate::domain::agents::color(agent.color.as_deref())))
            .collect();
        self.prompt.input.marks = self.agents.names.clone();
        let global = crate::domain::agents::effort_name();

        self.agents.profiles = roster
            .iter()
            .map(|agent| {
                let effort = crate::engine::roster::get(&agent.name)
                    .and_then(|entry| entry.effort)
                    .or_else(|| (agent.harness == "claude").then(|| global.clone()))
                    .filter(|effort| effort != "default")
                    .map_or_default(|effort| effort_label(&effort));

                (
                    agent.name.clone(),
                    (crate::domain::agents::sprite(agent).desynced(&agent.name), effort),
                )
            })
            .collect();

        self.agents.roster = roster;
        let thread = store::load(&self.id);

        // once per view: a test sets its own; a new space or subscription comes with the next view
        if self.agents.spaces.is_empty() && thread.as_ref().is_some_and(|thread| thread.space.is_some()) {
            self.agents.spaces = crate::domain::spaces::all();
        }

        self.agents.space = thread.as_ref().and_then(|thread| thread.space.clone());
        self.prompt.command.space.clone_from(&self.agents.space);
        self.agents.members = thread.map_or_default(|thread| thread.agents);
        self.prompt.mention.replaceable = self.agents.members.clone();
        self.changes_agents();
        self.sync_order();
        self.sync_sequencebars();
        self.sync_sandbox();
    }

    /// The box order after the members change: new ones at the front when @named, else at the end; each spawns.
    pub(super) fn sync_order(&mut self) {
        let first = self.agents.order.is_empty();
        let focused = self.focused_agent();

        self.agents.order.retain(|name| self.agents.members.contains(name));

        for name in self.agents.members.clone() {
            add_to_order(self, name);
        }

        self.agents.front.retain(|name| !self.agents.members.contains(name));
        self.keep_focus(focused);

        if first {
            self.stream.dirty = true;
        }
    }

    fn focused_agent(&self) -> Option<String> {
        let focus = self.agents.agents_focus.as_ref()?;

        self.agents.order.get(focus.at).cloned()
    }

    /// The box's order changed: AGENT, highlighted before, stays it. AGENT gone: 0 armed remove, 0 replace picker.
    fn keep_focus(&mut self, agent: Option<String>) {
        let at = agent.and_then(|agent| self.agents.order.iter().position(|name| *name == agent));

        let Some(focus) = self.agents.agents_focus.as_mut() else {
            return;
        };

        match at {
            Some(at) => focus.at = at,
            None => *focus = super::AgentsFocus::default(),
        }
    }

    /// NAMED were addressed: to the front of the box; one out of view spawns.
    pub(super) fn bring_front(&mut self, named: &[String]) {
        let focused = self.focused_agent();
        let shown: HashSet<String> = self
            .agents
            .slots
            .borrow()
            .iter()
            .map(|(name, _)| name.clone())
            .collect();

        for name in named.iter().rev() {
            bring_agent_front(self, name, &shown);
        }

        self.keep_focus(focused);
    }

    /// A spawn for 1 agent: an animation no other agent of the thread plays now.
    pub(super) fn new_spawn(&self) -> crate::domain::avatar::Spawn {
        let taken: Vec<usize> = self
            .agents
            .spawns
            .values()
            .filter(|spawn| !spawn.done())
            .map(|spawn| spawn.anim)
            .collect();

        crate::domain::avatar::Spawn::random_except(&taken)
    }

    /// A spawn (or its text decode) runs: frames at 30 per second.
    pub(super) fn spawning(&self) -> bool {
        self.agents.spawns.values().any(|spawn| !spawn.over()) || crate::features::cost::morphing()
    }

    /// The color of agent NAME now: warn yellow while a question waits on the owner, else its own.
    pub(super) fn color(&self, name: &str) -> Color {
        if self.thread.asks.iter().any(|ask| ask.agent == name) {
            theme::pal().attention()
        } else {
            self.agents.colors.get(name).copied().unwrap_or(theme::pal().accent)
        }
    }

    /// The agent colors now (blocked agents: yellow).
    pub(super) fn colors_now(&self) -> chat::Colors {
        let mut colors = self.agents.colors.clone();

        for ask in &self.thread.asks {
            colors.insert(ask.agent.clone(), theme::pal().attention());
        }

        colors
    }

    /// The avatar status of agent NAME.
    pub(super) fn avatar_status(&self, name: &str) -> crate::domain::avatar::Status {
        use crate::domain::avatar::Status;

        if self.thread.asks.iter().any(|ask| ask.agent == name) {
            Status::Blocked
        } else if self.thread.busy.contains(name) || self.thread.scanning.contains(name) || self.thread.working(name) {
            Status::Working
        } else if self.monitors.watches.iter().any(|watch| watch.agent == name) {
            Status::Thinking
        } else {
            Status::Idle
        }
    }

    /// The spawns over the header (and what is below it), in the agent colors.
    pub(super) fn draw_spawns(&mut self, frame: &mut Frame) {
        self.agents.spawns.retain(|_, spawn| !spawn.over());
        let area = frame.area();

        for (name, slot) in self.agents.slots.borrow().iter() {
            draw_spawns_sprite(self, frame, area, name, *slot);
        }
    }
}

struct SpawnGeometry {
    area: Rect,
    slot: Rect,
    origin: (i32, i32),
    color: Color,
}
fn draw_spawn_row(buffer: &mut ratatui::buffer::Buffer, geometry: &SpawnGeometry, index: usize, row: &str) {
    let SpawnGeometry {
        area,
        slot,
        origin: (x0, y0),
        color,
    } = *geometry;
    let bottom = i32::from(slot.y + slot.height);

    for (column, character) in row.chars().enumerate() {
        let (x, y) = (x0 + column as i32, y0 + index as i32);
        if x < i32::from(area.x)
            || y < i32::from(area.y)
            || x >= i32::from(area.right())
            || y >= i32::from(area.bottom()).min(bottom)
        {
            continue;
        }

        let inside = (i32::from(slot.x)..i32::from(slot.x + slot.width)).contains(&x)
            && (i32::from(slot.y)..bottom).contains(&y);
        if !inside && (character == ' ' || character == '\u{2800}') {
            continue;
        }

        buffer[(x as u16, y as u16)]
            .set_char(character)
            .set_style(theme::text().fg(color));
    }
}

fn add_to_order(view: &mut View, name: String) {
    if view.agents.order.contains(&name) {
        return;
    }

    if view.agents.front.contains(&name) {
        view.agents.order.insert(0, name.clone());
    } else {
        view.agents.order.push(name.clone());
    }

    let spawn = view.new_spawn();

    view.agents.spawns.insert(name, spawn);
}

fn bring_agent_front(view: &mut View, name: &str, shown: &HashSet<String>) {
    let Some(index) = view.agents.order.iter().position(|agent| agent == name) else {
        remember_front(view, name);
        return;
    };

    let agent = view.agents.order.remove(index);

    if !shown.contains(&agent) {
        let spawn = view.new_spawn();

        view.agents.spawns.insert(agent.clone(), spawn);
    }

    view.agents.order.insert(0, agent);
}

fn remember_front(view: &mut View, name: &str) {
    if !view.agents.front.iter().any(|agent| agent == name) {
        view.agents.front.push(name.to_string());
    }
}

fn draw_spawns_sprite(
    view: &View,
    frame: &mut Frame<'_>,
    area: ratatui::prelude::Rect,
    name: &String,
    slot: ratatui::prelude::Rect,
) {
    let Some(spawn) = view.agents.spawns.get(name) else {
        return;
    };

    let sprite = view.agents.profiles.get(name).map_or_else(
        || crate::domain::sprites::default_for(name).desynced(name),
        |(sprite, _)| sprite.clone(),
    );
    let Some(rows) = spawn.rows(&sprite.avatar, view.avatar_status(name)) else {
        return;
    };

    let color = view.color(name);
    let (ax, ay) = crate::domain::avatar::SPAWN_AT;
    let (x0, y0) = (i32::from(slot.x) - ax as i32, i32::from(slot.y) - ay as i32);
    let geometry = SpawnGeometry {
        area,
        slot,
        origin: (x0, y0),
        color,
    };
    let buffer = frame.buffer_mut();

    for (index, row) in rows.iter().enumerate() {
        draw_spawn_row(buffer, &geometry, index, row);
    }
}
