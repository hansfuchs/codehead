use super::sequence_preview::{SequenceMenuDraw, SequencePreview};
use super::{
    App, Field, Frame, KeyCode, KeyEvent, Position, Rect, SequenceMenu, UnicodeWidthStr, dropdown, sequence_default_get,
};

/// The new-thread form as the setup tutorial's coach sees it.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct FormPeek {
    pub picks: Vec<String>,
    /// Agent → the slug of the sequence picked for it.
    pub sequences: std::collections::BTreeMap<String, String>,
    /// The keys are on the agents.
    pub on_agents: bool,
    /// The sequence dropdown is open.
    pub menu: bool,
}

impl App {
    /// The repo (else the dir) the sequence default belongs to.
    pub(super) fn sequence_key(&self) -> String {
        self.repository.repo.as_ref().map_or_else(
            || self.cfg.cwd.display().to_string(),
            |repo| repo.path.display().to_string(),
        )
    }

    /// Reads the sequences of the task's repo again. A pick of a sequence the repo lacks is dropped.
    pub(crate) fn load_task_sequences(&mut self) {
        let dir = self
            .repository
            .repo
            .as_ref()
            .map_or_else(|| self.cfg.cwd.clone(), |repo| repo.path.clone());

        self.sequence_selection.sequence_lib = crate::engine::sequences::Library::load(Some(&dir));
        let lib = &self.sequence_selection.sequence_lib;

        let exists = |slug: &String| lib.sequences.iter().any(|sequence| sequence.slug == *slug);

        self.sequence_selection.sequence_default = sequence_default_get(&self.sequence_key())
            .filter(exists)
            .or_else(|| Some("default".to_string()).filter(exists));

        self.sequence_selection
            .agent_sequences
            .retain(|_, (slug, _)| slug.is_empty() || lib.sequences.iter().any(|sequence| sequence.slug == *slug));

        self.sequence_selection.sequence_menu = None;
    }

    /// The new thread's lead: the 1st picked agent in the cards' order.
    pub(super) fn task_lead(&self) -> Option<String> {
        self.agent_list
            .agents
            .iter()
            .find(|agent| self.compose.picks.contains(&agent.name))
            .map(|agent| agent.name.clone())
    }

    /// AGENT's (slug, start step) for the new thread, "" = none. The lead with 0 pick: the repo's last sequence.
    pub(super) fn sequence_of(&self, agent: &str) -> (String, usize) {
        if let Some(picked) = self.sequence_selection.agent_sequences.get(agent) {
            return picked.clone();
        }

        match &self.sequence_selection.sequence_default {
            Some(slug) if self.task_lead().as_deref() == Some(agent) => (slug.clone(), 0),
            _ => (String::new(), 0),
        }
    }

    /// AGENT's sequence as the dropdown's row (0: 0 sequence, I: the I-th sequence) and its start step.
    pub(super) fn sequence_at(&self, agent: &str) -> (usize, usize) {
        let (slug, start) = self.sequence_of(agent);

        match self
            .sequence_selection
            .sequence_lib
            .sequences
            .iter()
            .position(|sequence| sequence.slug == slug)
        {
            Some(i) => (i + 1, start),
            None => (0, 0),
        }
    }

    /// The resolved steps of sequence I (1-based; 0: 0 sequence → 0 steps).
    pub(super) fn sequence_steps(&self, i: usize) -> Vec<crate::engine::sequences::Resolved> {
        i.checked_sub(1)
            .and_then(|i| self.sequence_selection.sequence_lib.sequences.get(i))
            .map_or_default(|sequence| {
                crate::engine::sequences::resolve(sequence, &self.sequence_selection.sequence_lib)
            })
    }

    /// For the setup tutorial's coach: what the owner picked, 0 default in it.
    pub(crate) fn form_peek(&self) -> FormPeek {
        FormPeek {
            picks: self.compose.picks.clone(),
            sequences: self
                .sequence_selection
                .agent_sequences
                .iter()
                .map(|(agent, (slug, _))| (agent.clone(), slug.clone()))
                .collect(),
            on_agents: !self.tabs_focus && self.compose.field == Field::Agents,
            menu: self.sequence_selection.sequence_menu.is_some(),
        }
    }

    /// The keys on the new thread's agents.
    pub(crate) fn focus_agents(&mut self) {
        self.tabs_focus = false;
        self.compose.field = Field::Agents;
    }

    /// The sequence dropdown of the card under the cursor (`f`), on its sequence (steps closed).
    pub(super) fn open_sequence_menu(&mut self) {
        let Some(agent) = self
            .agent_list
            .agents
            .get(self.compose.pick_cursor)
            .map(|card| card.name.clone())
        else {
            return;
        };

        let (cursor, _) = self.sequence_at(&agent);

        self.sequence_selection.sequence_menu = Some(SequenceMenu {
            agent,
            cursor,
            offset: 0,
            sub: None,
        });
    }

    /// Sequence I for the dropdown's agent, from step START. A sequence for an unpicked agent picks it.
    pub(super) fn pick_sequence(&mut self, i: usize, start: usize) {
        if let Some(agent) = self.sequence_selection.sequence_menu.take().map(|menu| menu.agent) {
            self.pick_sequence_for(agent, i, start);
        }
    }

    /// Sequence I picked for AGENT, from step START. A sequence for an unpicked agent picks it.
    pub(super) fn pick_sequence_for(&mut self, agent: String, i: usize, start: usize) {
        let slug = i
            .checked_sub(1)
            .and_then(|i| self.sequence_selection.sequence_lib.sequences.get(i))
            .map_or_default(|sequence| sequence.slug.clone());

        let start = if slug.is_empty() {
            0
        } else {
            start.min(self.sequence_steps(i).len().saturating_sub(1))
        };

        if !slug.is_empty() && !self.compose.picks.contains(&agent) {
            self.compose.picks.push(agent.clone());
        }

        self.sequence_selection.agent_sequences.insert(agent, (slug, start));
    }

    /// Keys of the open sequence dropdown and its steps; a letter jumps to the next sequence with it.
    pub(super) fn sequence_menu_key(&mut self, key: KeyEvent) {
        let Some(menu) = self.sequence_selection.sequence_menu.as_ref() else {
            return;
        };

        let (cur, sub) = (menu.cursor, menu.sub);
        let agent = menu.agent.clone();
        let (fi, fs) = self.sequence_at(&agent);
        let count = self.sequence_selection.sequence_lib.sequences.len() + 1;

        if sequence_step_key(self, key, cur, sub) {
            return;
        }

        let set = |app: &mut App, cursor: usize| {
            set_sequence_cursor(app, cursor);
        };

        if let Some(next) =
            crate::ui::list_nav::key(&key, cur, count, dropdown::MAX_ROWS, crate::ui::list_nav::Keys::All)
        {
            set(self, next);
            return;
        }

        match key.code {
            KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => self.sequence_selection.sequence_menu = None,
            KeyCode::Char('k') => set(self, (cur + count - 1) % count),
            KeyCode::Char('j') => set(self, (cur + 1) % count),
            KeyCode::Enter | KeyCode::Right | KeyCode::Char(' ' | 'l') => {
                sequence_menu_enter(self, cur, fi, fs);
            }
            KeyCode::Char('0') => self.pick_sequence(0, 0),
            KeyCode::Char(letter) if letter.is_alphanumeric() => {
                sequence_menu_jump(self, cur, set, letter);
            }
            _ => {}
        }
    }

    /// A click with the sequence dropdown open: on a row opens its steps, on a step picks it, elsewhere closes it.
    pub(super) fn sequence_menu_click(&mut self, at: Position) {
        if let Some(&(_, step)) = self
            .preview
            .regions
            .sequence_steps
            .iter()
            .find(|(rect, _)| rect.contains(at))
        {
            let cur = self
                .sequence_selection
                .sequence_menu
                .as_ref()
                .map_or(0, |menu| menu.cursor);

            return self.pick_sequence(cur, step);
        }

        let Some(&(_, i)) = self
            .preview
            .regions
            .sequence_rows
            .iter()
            .find(|(rect, _)| rect.contains(at))
        else {
            self.sequence_selection.sequence_menu = None;
            return;
        };
        if i == 0 {
            return self.pick_sequence(0, 0);
        }

        let agent = self
            .sequence_selection
            .sequence_menu
            .as_ref()
            .map_or_default(|menu| menu.agent.clone());
        let (fi, fs) = self.sequence_at(&agent);
        let start = if i == fi { fs } else { 0 };

        self.sequence_selection.sequence_menu = Some(SequenceMenu {
            agent,
            cursor: i,
            offset: self
                .sequence_selection
                .sequence_menu
                .as_ref()
                .map_or(0, |menu| menu.offset),
            sub: Some((start, 0)),
        });
    }

    /// The open sequence dropdown at its agent's card, the steps of the sequence under the cursor beside it.
    pub(super) fn draw_sequence_menu(&mut self, frame: &mut Frame, bounds: Rect) {
        let Some((agent, cur, off, sub)) = self
            .sequence_selection
            .sequence_menu
            .as_ref()
            .map(|menu| (menu.agent.clone(), menu.cursor, menu.offset, menu.sub))
        else {
            return;
        };

        let (fi, fs) = self.sequence_at(&agent);
        let items = sequence_menu_items(self, fi);

        let count = items.len();
        let width = items
            .iter()
            .map(|row| row.text.width() + row.detail.width() + 8)
            .max()
            .unwrap_or(0)
            .clamp(30, 60) as u16;
        let anchor = sequence_menu_anchor(self, &agent);
        let Some(area) = dropdown::place(anchor, width, count, bounds, false) else {
            return;
        };

        let note = if sub.is_some() {
            "← back".to_string()
        } else {
            "→ start step".to_string()
        };

        // the parent: gray while the steps have the keys
        let (off, drawn) = dropdown::list_in(
            frame,
            area,
            dropdown::List {
                label: &format!("sequence of {agent}"),
                note: &note,
                rows: &items,
                cursor: cur,
                offset: off,
                empty: "no sequences",
            },
            sub.is_none(),
        );

        self.preview.regions.sequence_menu = area;
        self.preview.regions.sequence_rows.clone_from(&drawn);

        if let Some(menu) = self.sequence_selection.sequence_menu.as_mut() {
            menu.offset = off;
        }

        // the steps of the sequence under the cursor show at once; enter / → gives them the keys
        self.preview.regions.sequence_steps.clear();

        draw_sequence_steps(
            self,
            frame,
            &(SequenceMenuDraw {
                bounds,
                list_area: area,
                list_rows: drawn,
                cursor: cur,
                selected_sequence: fi,
                selected_step: fs,
                steps: sub,
            }),
        );
    }
}

fn set_sequence_cursor(app: &mut App, cursor: usize) {
    if let Some(menu) = app.sequence_selection.sequence_menu.as_mut() {
        menu.cursor = cursor;
    }
}

fn open_sequence_steps(cur: usize, fi: usize, fs: usize, menu: &mut SequenceMenu) {
    menu.sub = Some((if cur == fi { fs } else { 0 }, 0));
}

fn sequence_step_key(app: &mut App, key: KeyEvent, cur: usize, sub: Option<(usize, usize)>) -> bool {
    if let Some((step, _)) = sub {
        sequence_step_key_steps(app, key, cur, step);
        return true;
    }

    false
}

fn sequence_step_key_steps(app: &mut App, key: KeyEvent, cur: usize, step: usize) {
    let steps = app.sequence_steps(cur).len().max(1);

    let set = |app: &mut App, step: usize| {
        if let Some(menu) = app.sequence_selection.sequence_menu.as_mut() {
            menu.sub = Some((step, menu.sub.map_or(0, |x| x.1)));
        }
    };

    if let Some(next) = crate::ui::list_nav::key(&key, step, steps, dropdown::MAX_ROWS, crate::ui::list_nav::Keys::All)
    {
        set(app, next);
        return;
    }

    match key.code {
        KeyCode::Esc | KeyCode::Left | KeyCode::Char('h') => {
            if let Some(menu) = app.sequence_selection.sequence_menu.as_mut() {
                menu.sub = None;
            }
        }
        KeyCode::Char('k') => set(app, (step + steps - 1) % steps),
        KeyCode::Char('j') => set(app, (step + 1) % steps),
        KeyCode::Enter | KeyCode::Char(' ') => app.pick_sequence(cur, step),
        _ => {}
    }
}

fn sequence_menu_items(app: &mut App, fi: usize) -> Vec<dropdown::Row> {
    let mut items = vec![dropdown::Row {
        text: "no sequence".into(),
        detail: "free-form".into(),
        now: fi == 0,
        marks: Vec::new(),
    }];

    for (i, sequence) in app.sequence_selection.sequence_lib.sequences.iter().enumerate() {
        let count = crate::engine::sequences::resolve(sequence, &app.sequence_selection.sequence_lib).len();

        items.push(dropdown::Row {
            text: format!("◆ {}", sequence.name),
            detail: format!("{} ›", crate::domain::naming::counted(count, "step")),
            now: fi == i + 1,
            marks: Vec::new(),
        });
    }

    items
}

/// The row AGENT's sequence dropdown opens under: its card, or for a sidebar card the row above, right of the sidebar.
fn sequence_menu_anchor(app: &mut App, agent: &String) -> Rect {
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

fn draw_sequence_steps(app: &mut App, frame: &mut Frame<'_>, menu: &SequenceMenuDraw) {
    let Some(sequence) = menu
        .cursor
        .checked_sub(1)
        .and_then(|index| app.sequence_selection.sequence_lib.sequences.get(index))
        .cloned()
    else {
        return;
    };

    let preview = SequencePreview::new(sequence, &app.sequence_selection.sequence_lib);
    let Some(area) = preview.place(menu) else {
        return;
    };

    let (rows, offset) = preview.draw(frame, area, menu);

    // the steps in the place of the sequences: 0 sequence row to click
    if area.intersects(menu.list_area) {
        app.preview.regions.sequence_rows.clear();
    }

    app.preview.regions.sequence_steps = rows;

    if let Some(sequence_menu) = app.sequence_selection.sequence_menu.as_mut()
        && let Some((step, _)) = sequence_menu.sub
    {
        sequence_menu.sub = Some((step, offset));
    }
}

fn sequence_menu_enter(app: &mut App, cur: usize, fi: usize, fs: usize) {
    if cur == 0 {
        app.pick_sequence(0, 0);
    } else if let Some(menu) = app.sequence_selection.sequence_menu.as_mut() {
        // the steps: on the picked start when it is this sequence
        open_sequence_steps(cur, fi, fs, menu);
    }
}

fn sequence_menu_jump(app: &mut App, cur: usize, set: impl Fn(&mut App, usize), letter: char) {
    let lower = letter.to_ascii_lowercase();

    let hits: Vec<usize> = (0..app.sequence_selection.sequence_lib.sequences.len())
        .filter(|&i| {
            app.sequence_selection.sequence_lib.sequences[i]
                .name
                .to_lowercase()
                .starts_with(lower)
        })
        .map(|i| i + 1)
        .collect();

    if let Some(&next) = hits.iter().find(|&&i| i > cur).or(hits.first()) {
        set(app, next);
    }
}
