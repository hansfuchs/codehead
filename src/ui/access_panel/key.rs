use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Position;

use super::{Level, Panel, Pick, Template, TextArea};

impl Panel {
    pub(crate) fn key(&mut self, key: KeyEvent) -> Pick {
        if self.adding.is_some() {
            return adding_key(self, key);
        }

        self.error = None;
        self.note = None;

        match key.code {
            KeyCode::Esc => Pick::Close,
            KeyCode::Enter if self.cursor == self.add_row() => {
                self.adding = Some(TextArea::new(true, "a path: ~/data, /srv/shared …"));
                Pick::Stay
            }
            KeyCode::Enter => Pick::Save(self.own.clone()),
            KeyCode::Up | KeyCode::Char('k') => {
                self.cursor = self.cursor.saturating_sub(1);
                Pick::Stay
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.cursor = (self.cursor + 1).min(self.add_row());
                Pick::Stay
            }
            KeyCode::Char(' ' | 'l') | KeyCode::Right => self.step(true),
            KeyCode::Left | KeyCode::Char('h') => self.step(false),
            KeyCode::Char('d') | KeyCode::Backspace | KeyCode::Delete => self.reset(),
            KeyCode::Char('r') => self.save_repo_default(),
            _ => Pick::Stay,
        }
    }

    /// A click: on the template or a path row the next level, on the add row the path field.
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Pick {
        if !matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) {
            return Pick::Stay;
        }

        let at = Position::new(event.column, event.row);
        let Some(&(_, row)) = self.rows.iter().find(|(rect, _)| rect.contains(at)) else {
            return Pick::Stay;
        };

        self.cursor = row;

        if row == self.add_row() {
            return self.key(KeyEvent::from(KeyCode::Enter));
        }

        self.step(true)
    }

    /// The cursor row 1 level on (FORWARD) or back. A path's level equal to the default drops its rule.
    fn step(&mut self, forward: bool) -> Pick {
        if self.cursor == 0 {
            let next = next_template(self.template(), forward);

            self.own.template = (Some(next) != self.defaults.template).then_some(next);
            return Pick::Stay;
        }

        let Some(path) = self.paths.get(self.cursor - 1).cloned() else {
            return Pick::Stay;
        };

        let (level, _) = self.level_of(&path);
        let next = if forward { level.next() } else { level.next().next() };
        let mut without = self.own.clone();

        without.set(&path, None);

        let default = crate::domain::sandbox_access::effective(&self.defaults, &without).level(&path);

        self.own.set(&path, (next != default).then_some(next));

        Pick::Stay
    }

    /// The thread's own access becomes its repo's default: this thread's own access is empty after.
    fn save_repo_default(&mut self) -> Pick {
        let Some(repo) = self.repo.clone() else {
            self.error = Some("0 repo: 0 repo default".into());
            return Pick::Stay;
        };

        let mut merged = self.repo_own.clone();

        if self.own.template.is_some() {
            merged.template = self
                .own
                .template
                .filter(|template| Some(*template) != self.settings.template);
        }

        for rule in &self.own.rules {
            merged.set(&rule.path, Some(rule.level));
        }

        if let Err(error) = crate::domain::sandbox_access::set_repo_default(&repo, &merged) {
            self.error = Some(format!("repo default: {error}"));
            return Pick::Stay;
        }

        self.defaults = crate::domain::sandbox_access::effective(&self.settings, &merged);
        self.repo_own = merged;
        self.own = super::Access::default();
        self.note = Some(format!(
            "the default of {} now: enter keeps this thread on it",
            super::name_of(&repo)
        ));

        Pick::Stay
    }

    /// The row under the cursor back to its default: the settings' template, 0 own rule.
    fn reset(&mut self) -> Pick {
        if self.cursor == 0 {
            self.own.template = None;
        } else if let Some(path) = self.paths.get(self.cursor - 1).cloned() {
            self.own.set(&path, None);
        }

        Pick::Stay
    }
}

/// The template after (FORWARD) or before TEMPLATE, round.
fn next_template(template: Template, forward: bool) -> Template {
    let all = Template::ALL;
    let at = all.iter().position(|each| *each == template).unwrap_or(0);
    let step = if forward { 1 } else { all.len() - 1 };

    all[(at + step) % all.len()]
}

impl Panel {
    /// TEXT pasted into the open path input.
    pub(crate) fn paste(&mut self, text: &str) {
        if let Some(input) = self.adding.as_mut() {
            input.insert(text);
        }
    }
}

fn adding_key(panel: &mut Panel, key: KeyEvent) -> Pick {
    match key.code {
        KeyCode::Esc => {
            panel.adding = None;
            panel.error = None;
        }
        KeyCode::Enter => add_path(panel),
        _ => {
            if let Some(input) = panel.adding.as_mut() {
                input.key(key);
            }
        }
    }

    Pick::Stay
}

/// The typed path as a row with level read (the cursor on it). Err: 0 such dir or file.
fn add_path(panel: &mut Panel) {
    let typed = panel.adding.as_ref().map_or_default(TextArea::text);
    let typed = typed.trim();

    if typed.is_empty() {
        panel.adding = None;
        return;
    }

    let path = crate::infra::config::expand(typed);

    if !path.exists() {
        panel.error = Some(format!("{typed}: 0 such path"));
        return;
    }

    if !panel.paths.contains(&path) {
        panel.paths.push(path.clone());
    }

    panel.own.set(&path, Some(Level::Read));
    panel.cursor = panel.paths.iter().position(|row| *row == path).map_or(0, |i| i + 1);
    panel.adding = None;
}
