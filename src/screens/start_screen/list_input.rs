use super::{Act, App, Field, Input, KeyCode, KeyEvent, Outcome, Path, Row, Screen};
use crate::ui::textarea::is_filter_key;
use std::ops::ControlFlow;

impl App {
    pub(super) fn move_cursor(&mut self, delta: isize) {
        let count = self.note_list.rows.len();
        if count == 0 {
            return;
        }

        let cursor = (self.note_list.cursor as isize + delta).clamp(0, count as isize - 1) as usize;

        if cursor != self.note_list.cursor {
            self.note_list.cursor = cursor;
            self.preview.pscroll = 0;
        }
    }

    pub(super) fn fold(&mut self, open: bool) {
        let Some(row) = self.current().cloned() else { return };
        if let Row::Dir { path, collapsed, .. } = &row
            && fold_dir(self, open, path, *collapsed).is_break()
        {
            return;
        }

        if open || self.note_list.filter.is_some() {
            return;
        }

        // ← on a file / closed folder: fold the parent, cursor onto it
        let path = row.path().trim_end_matches('/');

        if let Some((parent, _)) = path.rsplit_once('/') {
            fold_parent(self, parent);
        }
    }

    pub(super) fn notes_key(&mut self, key: KeyEvent) {
        let filtered = self.note_list.filter.is_some();

        match key.code {
            KeyCode::Up => self.move_cursor(-1),
            KeyCode::Down => self.move_cursor(1),
            KeyCode::Home => self.move_cursor(isize::MIN / 2),
            KeyCode::End => self.move_cursor(isize::MAX / 2),
            KeyCode::Right => self.fold(true),
            KeyCode::Left => self.fold(false),
            // a query has spaces: there enter picks
            KeyCode::Char(' ') if !filtered => {
                self.toggle_select();
                self.move_cursor(1);
            }
            KeyCode::Enter if filtered && !self.cfg.copy_mode => {
                self.toggle_select();
                clear_notes_filter(self);
            }
            KeyCode::Enter => self.confirm_notes(),
            KeyCode::Esc if filtered => clear_notes_filter(self),
            KeyCode::Esc if self.cfg.copy_mode => self.outcome = Some(Outcome::Quit),
            // back to the task, selection kept
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => {
                self.compose.screen = Screen::Compose;
                self.compose.field = Field::Notes;
            }
            _ if is_filter_key(&key) => self.run(Act::Filter),
            _ => {
                self.note_list.filter_ta.key(key);
                self.sync_filter();
            }
        }
    }

    /// Repo of threads sidebar item I (worktrees ++ sessions).
    pub(super) fn trepo_of(&self, i: usize) -> Option<&Path> {
        let worktrees = self.thread_list.worktrees.as_deref().unwrap_or(&[]);

        match worktrees.get(i) {
            Some(worktree) => worktree.repo.as_deref(),
            None => self
                .thread_list
                .sessions
                .get(i - worktrees.len())
                .and_then(|session| session.repo.as_deref()),
        }
    }

    /// Keys of the threads sidebar: the thread list's (cards, its tabs, its filter, its actions),
    /// this screen's rows in the views worktrees / claude.
    pub(super) fn threads_list_key(&mut self, key: KeyEvent) -> crate::features::thread_list::Out {
        use crate::features::thread_list::Focus;
        let rows = !self.thread_list.tlist.view.cards()
            && self.thread_list.tlist.focus == Focus::List
            && !self.thread_list.tlist.modal();
        let before = (
            self.thread_list.tlist.cursor,
            self.thread_list.tlist.view,
            self.thread_list.tlist.query(),
        );

        let out = if rows {
            self.rows_key(key)
        } else {
            self.thread_list.tlist.key(key)
        };

        if before
            != (
                self.thread_list.tlist.cursor,
                self.thread_list.tlist.view,
                self.thread_list.tlist.query(),
            )
        {
            threads_view_changed(self, &before);
        }

        out
    }

    /// Keys on the rows of the views worktrees / claude (↑ on the top row: the view tabs; ←→,
    /// the filter: the thread list's).
    pub(super) fn rows_key(&mut self, key: KeyEvent) -> crate::features::thread_list::Out {
        use crate::features::thread_list::Out;
        let count = self.n_threads();

        match key.code {
            KeyCode::Up => rows_up(self),
            KeyCode::Down => rows_down(self, count),
            KeyCode::Enter => self.open_thread(),
            _ => return self.thread_list.tlist.key(key),
        }

        Out::None
    }

    pub(super) fn agents_key(&mut self, key: KeyEvent) {
        if self.agent_list.space_focus && self.agent_space_shown() {
            self.agent_space_key(key);
            return;
        }

        let step = |app: &mut Self, i: Option<usize>| {
            select_agent(app, i);
        };

        match key.code {
            KeyCode::Up => match self.agent_step(0, -1) {
                None => self.agents_up_from_top(),
                i => step(self, i),
            },
            KeyCode::Down => step(self, self.agent_step(0, 1)),
            KeyCode::Left => step(self, self.agent_step(-1, 0)),
            KeyCode::Right => step(self, self.agent_step(1, 0)),
            KeyCode::Esc
                if self
                    .agent_list
                    .afilter
                    .as_deref()
                    .is_some_and(|query| !query.is_empty()) =>
            {
                self.agent_list.afilter = None;
                self.agent_list.afilter_ta.set_text("");
                self.agent_list.aoffset = 0;
            }
            KeyCode::Enter => self.run(Act::EditAgent),
            _ if is_filter_key(&key) => self.run(Act::AgentFilter),
            _ => self.type_agent_filter(key),
        }
    }

    fn type_agent_filter(&mut self, key: KeyEvent) {
        if matches!(self.agent_list.afilter_ta.key(key), Input::Handled) {
            self.sync_afilter();
            self.preview.pscroll = 0;
        }
    }

    pub(super) fn toggle_pick(&mut self) {
        let Some(agent) = self.agent_list.agents.get(self.compose.pick_cursor) else {
            return;
        };

        let name = agent.name.clone();

        self.compose.start.gone.clear();

        if let Some(i) = self.compose.picks.iter().position(|pick| *pick == name) {
            self.compose.picks.remove(i);
            return;
        }

        // 0 pick the space reaches: this one is the lead, not a joiner of one out of sight
        if self.task_agents().is_empty() {
            self.compose.picks.clear();
        }

        self.compose.picks.push(name);
    }
}

fn select_agent(app: &mut App, i: Option<usize>) {
    if let Some(i) = i {
        app.agent_list.acursor = i;
        app.preview.pscroll = 0;
    }
}

fn clear_notes_filter(app: &mut App) {
    app.note_list.filter_ta.set_text("");
    app.note_list.filter = None;
    app.rebuild();
}

fn fold_dir(app: &mut App, open: bool, path: &String, collapsed: bool) -> ControlFlow<()> {
    if open && collapsed {
        app.note_list.collapsed.remove(path);
        app.rebuild();
        return ControlFlow::Break(());
    }

    if open {
        app.move_cursor(1);
        return ControlFlow::Break(());
    }

    if !collapsed {
        app.note_list.collapsed.insert(path.clone());
        app.rebuild();
        return ControlFlow::Break(());
    }

    ControlFlow::Continue(())
}

fn rows_up(app: &mut App) {
    if app.thread_list.tcursor == 0 {
        app.thread_list.tlist.focus_views();
    } else {
        app.thread_list.tcursor -= 1;
        app.preview.pscroll = 0;
    }
}

fn fold_parent(app: &mut App, parent: &str) {
    let parent = format!("{parent}/");

    app.note_list.collapsed.insert(parent.clone());
    app.rebuild();

    if let Some(i) = app.note_list.rows.iter().position(|row| row.path() == parent) {
        app.note_list.cursor = i;
    }
}

fn threads_view_changed(app: &mut App, before: &(usize, crate::features::thread_list::View, String)) {
    app.preview.pscroll = 0;

    if before.1 != app.thread_list.tlist.view || before.2 != app.thread_list.tlist.query() {
        app.thread_list.tcursor = 0;
    }
}

fn rows_down(app: &mut App, count: usize) {
    if app.thread_list.tcursor + 1 < count {
        app.thread_list.tcursor += 1;
        app.preview.pscroll = 0;
    }
}
