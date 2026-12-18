use super::flow_preview::{FlowMenuDraw, FlowPreview};
use super::{
    App, FlowMenu, Frame, KeyCode, KeyEvent, KeyModifiers, Position, Rect, UnicodeWidthStr, dropdown, fuzzy,
    repo_defaults::flow_default_get, where_menu::delete_from_query,
};

impl App {
    /// The repo (else the dir) the flow default belongs to.
    pub(super) fn flow_key(&self) -> String {
        self.repository.repo.as_ref().map_or_else(
            || self.cfg.cwd.display().to_string(),
            |repo| repo.path.display().to_string(),
        )
    }

    /// The flows of the task's repo read again; the lead's default: the repo's last flow, else
    /// the default pipeline (every thread runs it, 0 pick needed). A pick of a flow the repo
    /// lacks: 0 flow.
    pub(crate) fn load_task_flows(&mut self) {
        let dir = self
            .repository
            .repo
            .as_ref()
            .map_or_else(|| self.cfg.cwd.clone(), |repo| repo.path.clone());

        self.flow_selection.flow_lib = crate::engine::flows::Library::load(Some(&dir));
        let lib = &self.flow_selection.flow_lib;

        let exists = |slug: &String| lib.flows.iter().any(|flow| flow.slug == *slug);

        self.flow_selection.flow_default = flow_default_get(&self.flow_key())
            .filter(exists)
            .or_else(|| Some("default".to_string()).filter(exists));

        self.flow_selection
            .agent_flows
            .retain(|_, (slug, _)| slug.is_empty() || lib.flows.iter().any(|flow| flow.slug == *slug));

        self.flow_selection.flow_menu = None;
    }

    /// The new thread's agents in the order of the picks (the 1st leads), the ones its space reaches.
    pub(super) fn task_agents(&self) -> Vec<&crate::domain::agents::Agent> {
        let space = self.thread_space();

        self.compose
            .picks
            .iter()
            .filter_map(|pick| self.agent_list.agents.iter().find(|agent| agent.name == *pick))
            .filter(|agent| crate::domain::spaces::meet(agent.space.as_deref(), space.as_deref()))
            .collect()
    }

    pub(super) fn drop_picks_out_of_reach(&mut self) {
        self.compose.picks = self.task_agents().iter().map(|agent| agent.name.clone()).collect();
    }

    /// The new thread's lead: the 1st pick.
    pub(super) fn task_lead(&self) -> Option<String> {
        self.task_agents().first().map(|agent| agent.name.clone())
    }

    /// AGENT's flow for the new thread: (slug, start step); "" = 0 flow. The lead with 0 pick: the
    /// repo's last flow.
    pub(super) fn flow_of(&self, agent: &str) -> (String, usize) {
        if let Some(picked) = self.flow_selection.agent_flows.get(agent) {
            return picked.clone();
        }

        match &self.flow_selection.flow_default {
            Some(slug) if self.task_lead().as_deref() == Some(agent) => (slug.clone(), 0),
            _ => (String::new(), 0),
        }
    }

    /// AGENT's flow as the dropdown's row (0: 0 flow, I: the I-th flow) and its start step.
    pub(super) fn flow_at(&self, agent: &str) -> (usize, usize) {
        let (slug, start) = self.flow_of(agent);

        match self
            .flow_selection
            .flow_lib
            .flows
            .iter()
            .position(|flow| flow.slug == slug)
        {
            Some(i) => (i + 1, start),
            None => (0, 0),
        }
    }

    /// The resolved steps of flow I (1-based; 0: 0 flow → 0 steps).
    pub(super) fn flow_steps(&self, i: usize) -> Vec<crate::engine::flows::Resolved> {
        i.checked_sub(1)
            .and_then(|i| self.flow_selection.flow_lib.flows.get(i))
            .map_or_default(|flow| crate::engine::flows::resolve(flow, &self.flow_selection.flow_lib))
    }

    /// The flow field for the setup tutorial's coach: (the flow dropdown open, the picked flow's
    /// slug; None: 0 flow).
    pub(crate) fn flow_peek(&self) -> (bool, Option<String>) {
        let lead = self.task_lead().map(|name| self.flow_of(&name).0);
        let slug = lead
            .into_iter()
            .chain(self.flow_selection.agent_flows.values().map(|picked| picked.0.clone()))
            .find(|slug| !slug.is_empty());

        (self.flow_selection.flow_menu.is_some(), slug)
    }

    /// The flow dropdown of the card under the cursor (`f`), on its flow (steps closed).
    pub(super) fn open_flow_menu(&mut self) {
        let Some(agent) = self
            .agent_list
            .agents
            .get(self.compose.pick_cursor)
            .map(|card| card.name.clone())
        else {
            return;
        };

        let (cursor, _) = self.flow_at(&agent);

        self.flow_selection.flow_menu = Some(FlowMenu {
            agent,
            cursor,
            offset: 0,
            query: String::new(),
            sub: None,
        });
    }

    /// Flow I picked for the dropdown's agent, from step START: the dropdown closes. A flow for an
    /// unpicked agent picks it.
    pub(super) fn pick_flow(&mut self, i: usize, start: usize) {
        if let Some(agent) = self.flow_selection.flow_menu.take().map(|menu| menu.agent) {
            self.pick_flow_for(agent, i, start);
        }
    }

    /// Flow I picked for AGENT, from step START. A flow for an unpicked agent picks it.
    pub(super) fn pick_flow_for(&mut self, agent: String, i: usize, start: usize) {
        let slug = i
            .checked_sub(1)
            .and_then(|i| self.flow_selection.flow_lib.flows.get(i))
            .map_or_default(|flow| flow.slug.clone());

        let start = if slug.is_empty() {
            0
        } else {
            start.min(self.flow_steps(i).len().saturating_sub(1))
        };

        if !slug.is_empty() && !self.compose.picks.contains(&agent) {
            self.compose.picks.push(agent.clone());
        }

        self.flow_selection.agent_flows.insert(agent, (slug, start));
    }

    /// The flow dropdown's rows: 0 (0 flow), then the flows; with QUERY its matches, the best first.
    fn flow_rows(&self, query: &str) -> Vec<usize> {
        let flows = &self.flow_selection.flow_lib.flows;
        let names = std::iter::once("0 flow").chain(flows.iter().map(|flow| flow.name.as_str()));
        let mut rows: Vec<(i64, usize)> = names
            .enumerate()
            .filter_map(|(i, name)| fuzzy(query, name).map(|score| (score, i)))
            .collect();

        rows.sort_by_key(|&(score, _)| std::cmp::Reverse(score));

        rows.into_iter().map(|(_, i)| i).collect()
    }

    /// Keys of the open flow dropdown: ↑↓ move, enter / → the flow's steps (0 flow: picked),
    /// text filters, esc clears the filter, then closes (← closes). In the steps: ↑↓, enter
    /// picks, esc / ← back.
    pub(super) fn flow_menu_key(&mut self, key: KeyEvent) {
        let Some(menu) = self.flow_selection.flow_menu.as_ref() else {
            return;
        };

        let cur = menu.cursor;

        if let Some((step, _)) = menu.sub {
            flow_step_key_steps(self, key, cur, step);
            return;
        }

        let query = menu.query.clone();
        let rows = self.flow_rows(&query);
        let row = rows.iter().position(|&i| i == cur);
        let keys = crate::ui::list_nav::Keys::All;

        if let Some(next) = crate::ui::list_nav::key(&key, row.unwrap_or(0), rows.len(), dropdown::MAX_ROWS, keys) {
            set_flow_cursor(self, rows[next]);
            return;
        }

        let typed = (key.modifiers - KeyModifiers::SHIFT).is_empty();
        let mut edited = None;

        match key.code {
            KeyCode::Esc if !query.is_empty() => edited = Some(String::new()),
            KeyCode::Esc | KeyCode::Left => self.flow_selection.flow_menu = None,
            KeyCode::Enter | KeyCode::Right if row.is_some() => flow_menu_enter(self, cur),
            KeyCode::Char(' ') if query.is_empty() => flow_menu_enter(self, cur),
            KeyCode::Backspace | KeyCode::Char('u' | 'w' | 'h') if delete_from_query(key, &query, &mut edited) => {}
            KeyCode::Char(character) if typed => edited = Some(format!("{query}{character}")),
            _ => {}
        }

        if let Some(query) = edited {
            self.filter_flow_menu(query);
        }
    }

    /// A new filter: the cursor on the best match; 0 filter: on the agent's flow.
    fn filter_flow_menu(&mut self, query: String) {
        let best = self.flow_rows(&query).first().copied();
        let agent = self.flow_selection.flow_menu.as_ref().map(|menu| menu.agent.clone());
        let current = agent.map_or(0, |agent| self.flow_at(&agent).0);

        if let Some(menu) = self.flow_selection.flow_menu.as_mut() {
            menu.cursor = best.filter(|_| !query.is_empty()).unwrap_or(current);
            menu.offset = 0;
            menu.query = query;
        }
    }

    /// A click with the flow dropdown open: a flow row opens its steps (0 flow: picked), a step
    /// row picks it, a click next to them closes the dropdown.
    pub(super) fn flow_menu_click(&mut self, at: Position) {
        if let Some(&(_, step)) = self
            .preview
            .regions
            .flow_steps
            .iter()
            .find(|(rect, _)| rect.contains(at))
        {
            let cur = self.flow_selection.flow_menu.as_ref().map_or(0, |menu| menu.cursor);

            return self.pick_flow(cur, step);
        }

        let Some(&(_, i)) = self
            .preview
            .regions
            .flow_rows
            .iter()
            .find(|(rect, _)| rect.contains(at))
        else {
            self.flow_selection.flow_menu = None;
            return;
        };
        if i == 0 {
            return self.pick_flow(0, 0);
        }

        set_flow_cursor(self, i);
        flow_menu_enter(self, i);
    }

    /// The dropdown's rows of FLOWS (0: 0 flow), the agent's flow FI marked.
    fn flow_menu_items(&self, flows: &[usize], fi: usize) -> Vec<dropdown::Row> {
        flows
            .iter()
            .map(|&i| {
                let (text, detail) = match i.checked_sub(1).map(|at| &self.flow_selection.flow_lib.flows[at]) {
                    Some(flow) => (
                        format!("◆ {}", flow.name),
                        format!("{} ›", crate::domain::naming::counted(self.flow_steps(i).len(), "step")),
                    ),
                    None => ("0 flow".into(), "free-form".into()),
                };

                dropdown::Row {
                    text,
                    detail,
                    now: fi == i,
                    marks: Vec::new(),
                }
            })
            .collect()
    }

    /// The open flow dropdown at its agent's card, the steps dropdown of the flow under the cursor
    /// beside it.
    pub(super) fn draw_flow_menu(&mut self, frame: &mut Frame, bounds: Rect) {
        let Some(FlowMenu {
            agent,
            cursor: cur,
            offset: off,
            query,
            sub,
        }) = self.flow_selection.flow_menu.clone()
        else {
            return;
        };

        let (fi, fs) = self.flow_at(&agent);
        let flows = self.flow_rows(&query);
        let items = self.flow_menu_items(&flows, fi);

        let count = items.len();
        let width = flow_menu_width(&items);
        let anchor = flow_menu_anchor(self, &agent);
        let Some(area) = dropdown::place(anchor, width, count, bounds, false) else {
            return;
        };

        let all = self.flow_selection.flow_lib.flows.len() + 1;
        let (label, note) = flow_menu_label(&agent, &query, &format!("{count} of {all}"));
        let note = if sub.is_some() { "← back" } else { &note };

        // the parent: gray while the steps have the keys
        let (off, drawn) = dropdown::list_in(
            frame,
            area,
            dropdown::List {
                label: &label,
                note,
                rows: &items,
                cursor: flows.iter().position(|&i| i == cur).unwrap_or(0),
                offset: off,
                empty: "0 matches",
            },
            sub.is_none(),
        );

        self.preview.regions.flow_menu = area;
        self.preview.regions.flow_rows = drawn.iter().map(|&(rect, row)| (rect, flows[row])).collect();

        if let Some(menu) = self.flow_selection.flow_menu.as_mut() {
            menu.offset = off;
        }

        // the flow under the cursor: its rail beside the list at once (the flows tab's look);
        // enter / →: the rail takes the keys (the start step)
        self.preview.regions.flow_steps.clear();

        if flows.is_empty() {
            return;
        }

        draw_flow_steps(
            self,
            frame,
            &(FlowMenuDraw {
                bounds,
                list_area: area,
                list_rows: drawn,
                cursor: cur,
                selected_flow: fi,
                selected_step: fs,
                steps: sub,
            }),
        );
    }
}

/// The menu's label and, on its right, the note.
fn flow_menu_label(agent: &str, query: &str, matches: &str) -> (String, String) {
    if query.is_empty() {
        (format!("flow of {agent}"), "type: filter · → start step".to_string())
    } else {
        (format!("flow of {agent} › {query}"), matches.to_string())
    }
}

fn flow_menu_width(items: &[dropdown::Row]) -> u16 {
    items
        .iter()
        .map(|row| row.text.width() + row.detail.width() + 8)
        .max()
        .unwrap_or(0)
        .clamp(30, 60) as u16
}

fn set_flow_cursor(app: &mut App, cursor: usize) {
    if let Some(menu) = app.flow_selection.flow_menu.as_mut() {
        menu.cursor = cursor;
    }
}

fn flow_step_key_steps(app: &mut App, key: KeyEvent, cur: usize, step: usize) {
    let steps = app.flow_steps(cur).len().max(1);

    let set = |app: &mut App, step: usize| {
        if let Some(menu) = app.flow_selection.flow_menu.as_mut() {
            menu.sub = Some((step, menu.sub.map_or(0, |x| x.1)));
        }
    };

    if let Some(next) = crate::ui::list_nav::key(&key, step, steps, dropdown::MAX_ROWS, crate::ui::list_nav::Keys::All)
    {
        set(app, next);
        return;
    }

    match key.code {
        KeyCode::Esc | KeyCode::Left => {
            if let Some(menu) = app.flow_selection.flow_menu.as_mut() {
                menu.sub = None;
            }
        }
        KeyCode::Enter | KeyCode::Char(' ') => app.pick_flow(cur, step),
        _ => {}
    }
}

/// The row the flow dropdown of AGENT opens under: its card in the agents grid; a card in the
/// sidebar: the row above the card, right of the sidebar (the dropdown's top at the card).
fn flow_menu_anchor(app: &mut App, agent: &String) -> Rect {
    let named = |i: &usize| app.agent_list.agents.get(*i).is_some_and(|card| card.name == *agent);
    let grid = app.preview.regions.menu_rows.iter().find(|(_, i)| named(i));
    if let Some((rect, _)) = grid {
        return *rect;
    }

    let sidebar = &app.compose.sidebar;

    sidebar
        .regions
        .agents
        .iter()
        .find(|(_, i)| named(i))
        .map_or(Rect::default(), |(card, _)| Rect {
            x: sidebar.rect.right(),
            y: card.y.saturating_sub(1),
            width: 1,
            height: 1,
        })
}

fn draw_flow_steps(app: &mut App, frame: &mut Frame<'_>, menu: &FlowMenuDraw) {
    let Some(flow) = menu
        .cursor
        .checked_sub(1)
        .and_then(|index| app.flow_selection.flow_lib.flows.get(index))
        .cloned()
    else {
        return;
    };

    let preview = FlowPreview::new(flow, &app.flow_selection.flow_lib);
    let Some(area) = preview.place(menu) else {
        return;
    };

    let (rows, offset) = preview.draw(frame, area, menu);

    // the steps in the place of the flows: 0 flow row to click
    if area.intersects(menu.list_area) {
        app.preview.regions.flow_rows.clear();
    }

    app.preview.regions.flow_steps = rows;

    if let Some(flow_menu) = app.flow_selection.flow_menu.as_mut()
        && let Some((step, _)) = flow_menu.sub
    {
        flow_menu.sub = Some((step, offset));
    }
}

/// Flow CUR: 0 flow is picked, a flow opens its steps (on the picked start when it is the agent's).
fn flow_menu_enter(app: &mut App, cur: usize) {
    if cur == 0 {
        app.pick_flow(0, 0);
        return;
    }

    let agent = app.flow_selection.flow_menu.as_ref().map(|menu| menu.agent.clone());
    let (flow, step) = agent.map_or((0, 0), |agent| app.flow_at(&agent));

    if let Some(menu) = app.flow_selection.flow_menu.as_mut() {
        menu.sub = Some((if cur == flow { step } else { 0 }, 0));
    }
}
