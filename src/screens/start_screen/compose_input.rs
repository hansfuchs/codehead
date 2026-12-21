use super::{Act, App, Field, Input, KeyCode, KeyEvent, KeyModifiers};

impl App {
    /// The task's fields top to bottom: drafts row, prompt, title, works in (repo, branch + its
    /// boxes: a git repo), issue, access, agents, notes. First run: prompt, works in,
    /// agents.
    pub(super) fn fields(&self) -> Vec<Field> {
        if self.code_form.open {
            let space = self.space_row_shown().then_some(Field::Space);
            let place = (!self.repository.wheres.is_empty()).then_some(Field::Where);

            return [Field::Prompt, Field::Agents]
                .into_iter()
                .chain(space)
                .chain(place)
                .collect();
        }

        let simple = self.compose.simple;
        let mut fields = if simple { vec![] } else { vec![Field::Drafts] };

        fields.push(Field::Prompt);

        if !simple {
            fields.push(Field::Title);
        }

        // the repo row: always (the picker finds a repo also when codehead runs outside of one)
        fields.push(Field::Repo);

        if self.space_row_shown() {
            fields.push(Field::Space);
        }

        if !self.repository.wheres.is_empty() {
            fields.push(Field::Where);
        }

        if !self.repository.wheres.is_empty() && !simple {
            fields.push(Field::Opts);
        }

        if self.issue_row_shown() && !simple {
            fields.push(Field::Issue);
        }

        if !simple {
            fields.push(Field::Access);
        }

        if self.compose.sidebar.shown() {
            fields.push(Field::Devices);
        }

        fields.push(Field::Agents);

        if !simple {
            fields.push(Field::Notes);
        }

        fields
    }

    /// ↑↓ to the field D steps away: above the top one the tabs row, below the last 0 move (the
    /// first-run form: the full form, the keys on its next field).
    pub(super) fn go_field(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields.iter().position(|x| *x == self.compose.field).unwrap_or(0) as isize + delta;

        if at < 0 {
            self.tabs_focus = !self.code_form.open;
        } else if let Some(&x) = fields.get(at as usize) {
            enter_field(self, delta, x);
        } else if self.compose.simple {
            self.more_options();
            self.go_field(delta);
        }
    }

    /// The first-run form → the full form.
    pub(super) fn more_options(&mut self) {
        self.compose.simple = false;
    }

    /// First run (0 threads on disk): the short form.
    pub(crate) fn first_run(&mut self) {
        let none = std::fs::read_dir(crate::engine::store::threads_dir()).map_or(true, |mut dir| dir.next().is_none());

        self.compose.simple = none && self.compose.screen == super::Screen::Compose;
    }

    pub(super) fn compose_key(&mut self, key: KeyEvent) {
        self.sync_task_space();

        if self.sequence_switch_key(key) || self.sidebar_key(key) || compose_shortcut(self, key) {
            return;
        }

        match self.compose.field {
            Field::Drafts => compose_drafts_key(self, key),
            Field::Repo => compose_repo_key(self, key),
            Field::Space => self.space_row_key(key),
            Field::Issue => compose_issue_key(self, key),
            Field::Access => self.task_access_key(key),
            Field::Where => compose_where_key(self, key),
            Field::Opts => compose_opts_key(self, key),
            Field::Notes => compose_notes_key(self, key),
            Field::Agents => compose_agents_key(self, key),
            Field::Devices => {}
            _ => {
                compose_key_input(self, key);
            }
        }
    }
}

fn step_pick_cursor(app: &mut App, dx: isize, dy: isize) -> bool {
    if let Some(i) = App::grid_step(&app.compose.pick_places, app.compose.pick_cursor, dx, dy) {
        app.compose.pick_cursor = i;
        true
    } else {
        false
    }
}

fn enter_field(app: &mut App, delta: isize, x: Field) {
    app.compose.field = x;

    // the opts boxes from above: the 1st, from below: the last
    if x == Field::Opts {
        app.repository.opt_i = usize::from(delta <= 0);
    }
}

fn compose_key_input(app: &mut App, key: KeyEvent) {
    // the place in the code goes like an attachment under the text
    if key.code == KeyCode::Backspace && app.compose.field == Field::Prompt && app.compose.prompt.is_empty() {
        app.code_form.place = None;
    }

    let input = if app.compose.field == Field::Title {
        &mut app.compose.title
    } else {
        &mut app.compose.prompt
    };

    let _: Input = input.key(key);
}

fn compose_shortcut(app: &mut App, key: KeyEvent) -> bool {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let plain = !key.modifiers.contains(KeyModifiers::SHIFT);

    match key.code {
        KeyCode::Esc => (),
        // cmd+enter (SUPER) needs a terminal that reports it (kitty keyboard protocol)
        KeyCode::Enter if ctrl || alt || key.modifiers.contains(KeyModifiers::SUPER) => app.start(),
        KeyCode::Char('s') if ctrl => app.run(Act::SaveDraft),
        // ctrl+v / ⌘v in the prompt, like Claude Code: the clipboard image, else its text
        KeyCode::Char('v' | 'V')
            if app.compose.field == Field::Prompt && (ctrl || key.modifiers.contains(KeyModifiers::SUPER)) =>
        {
            let pasted = app.compose.paster.clipboard();

            app.paste_prompt(pasted);
        }
        // the prompt (top field): ↑ on its 1st row / ↓ on its last row leave it
        KeyCode::Up if app.compose.field == Field::Prompt && plain && app.compose.prompt.on_first_row() => {
            app.go_field(-1);
        }
        KeyCode::Down if app.compose.field == Field::Prompt && plain && app.compose.prompt.on_last_row() => {
            app.go_field(1);
        }
        KeyCode::Left if key.modifiers.is_empty() && app.compose.sidebar.shown() && at_left_edge(app) => {
            app.enter_sidebar();
        }
        KeyCode::Enter | KeyCode::Down if app.compose.field == Field::Title => app.go_field(1),
        KeyCode::Up if app.compose.field == Field::Title => app.go_field(-1),
        _ => return false,
    }

    true
}

/// ← here leaves the form for the sidebar: a text field at its start, the drafts row on its 1st
/// button, the space row on its 1st space, a form field with 0 own ←.
fn at_left_edge(app: &App) -> bool {
    match app.compose.field {
        Field::Prompt => app.compose.prompt.cursor() == (0, 0),
        Field::Title => app.compose.title.cursor() == (0, 0),
        Field::Drafts => app.draft_btn() == usize::from(app.draft_selection.drafts.is_empty()),
        Field::Space => app.task_space.cursor == 0,
        Field::Devices | Field::Agents => false,
        _ => true,
    }
}

fn compose_drafts_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Char(' ') if app.draft_btn() == 0 => app.open_drafts(),
        KeyCode::Enter | KeyCode::Char(' ') if app.draft_btn() == 2 => app.open_compose_files(),
        KeyCode::Enter | KeyCode::Char(' ') => app.save_draft(),
        KeyCode::Left | KeyCode::Char('h') => {
            app.draft_selection.draft_btn = app.draft_btn().saturating_sub(1);
        }
        KeyCode::Right | KeyCode::Char('l') => app.draft_selection.draft_btn = (app.draft_btn() + 1).min(2),
        KeyCode::Down => app.go_field(1),
        KeyCode::Up => app.go_field(-1),
        _ => {}
    }
}

fn compose_repo_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Char(' ') => app.open_repo_pick(),
        KeyCode::Up => app.go_field(-1),
        KeyCode::Down => app.go_field(1),
        _ => {}
    }
}

/// The issue row: enter / space: the picker, ⌫ / del: the picked issue off (the task text stays).
fn compose_issue_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char(' ') | KeyCode::Enter => app.open_issues(),
        KeyCode::Backspace | KeyCode::Delete => app.issues.pick = None,
        KeyCode::Up => app.go_field(-1),
        KeyCode::Down => app.go_field(1),
        _ => {}
    }
}

fn compose_where_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Char(' ') => app.open_where(),
        KeyCode::Up => app.go_field(-1),
        KeyCode::Down => app.go_field(1),
        _ => {}
    }
}

fn compose_opts_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Char(' ') => app.toggle_opt(app.repository.opt_i),
        KeyCode::Up | KeyCode::Char('k') if app.repository.opt_i > 0 => app.repository.opt_i -= 1,
        KeyCode::Down | KeyCode::Char('j') if app.repository.opt_i == 0 => app.repository.opt_i = 1,
        KeyCode::Up => app.go_field(-1),
        KeyCode::Enter | KeyCode::Down => app.go_field(1),
        _ => {}
    }
}

fn compose_notes_key(app: &mut App, key: KeyEvent) {
    match key.code {
        KeyCode::Enter | KeyCode::Char(' ') => app.open_notes(),
        KeyCode::Up => app.go_field(-1),
        KeyCode::Backspace | KeyCode::Delete => {
            app.note_list.selected.clear();
            app.compose.carry.clear();
        }
        _ => {}
    }
}

fn compose_agents_key(app: &mut App, key: KeyEvent) {
    let step = |app: &mut App, dx, dy| step_pick_cursor(app, dx, dy);

    match key.code {
        KeyCode::Left | KeyCode::Char('h') => {
            step(app, -1, 0);
        }
        KeyCode::Right | KeyCode::Char('l') => {
            step(app, 1, 0);
        }
        KeyCode::Char(' ') => app.toggle_pick(),
        KeyCode::Up | KeyCode::Char('k') => {
            step_up_or_leave(app, step);
        }
        KeyCode::Down | KeyCode::Char('j') => {
            if !step(app, 0, 1) {
                app.go_field(1);
            }
        }
        KeyCode::Enter => app.go_field(1),
        _ => {}
    }
}

fn step_up_or_leave(app: &mut App, step: impl Fn(&mut App, isize, isize) -> bool) {
    if !step(app, 0, -1) {
        app.go_field(-1);
    }
}
