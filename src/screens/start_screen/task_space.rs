//! The space of the new thread: the repo's, else the owner's pick, which takes the repo into that space at the start.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{App, Field, KeyCode, KeyEvent};
use crate::domain::spaces::{self, Space, file};
use crate::features::settings::spaces::{Exit, SpaceForm};
use crate::ui::{space_filter, theme};

/// The repo whose values `TaskSpace` holds.
enum Resolved {
    /// New spaces since the values were read for this repo (None: 0 repo read yet).
    Stale(Option<PathBuf>),
    /// The values are of this repo (None: 0 repo).
    Repo(Option<PathBuf>),
}

pub(super) struct TaskSpace {
    /// The spaces dir (tests: a temp dir).
    pub(super) dir: PathBuf,
    /// The spaces, loaded with the roster (tests: the ones the test sets).
    pub(super) spaces: Vec<Space>,
    /// Why the spaces' files do not load: 0 thread starts in a repo then, its space is unknown.
    broken: Option<String>,
    /// The repo of the values below.
    resolved: Resolved,
    /// The repo's space: by its folder or its origin owner.
    pub(super) found: Option<String>,
    /// The repo's origin (host, owner).
    owner: Option<(String, String)>,
    /// The owner's pick on the row `space`.
    pub(super) picked: Option<String>,
    /// The row's cursor: a space's index, `spaces.len()`: `+ new space`.
    pub(super) cursor: usize,
    /// `+ new space`: the new space form over the task.
    pub(super) form: Option<SpaceForm>,
}

impl TaskSpace {
    /// The spaces of DIR; 0 dir: 0 spaces (the tests set theirs, the tutorial has none).
    pub(super) fn load(dir: Option<&Path>) -> Self {
        let mut task_space = Self {
            dir: dir.map_or_else(spaces::dir, Path::to_path_buf),
            spaces: Vec::new(),
            broken: None,
            resolved: Resolved::Stale(None),
            found: None,
            owner: None,
            picked: None,
            cursor: 0,
            form: None,
        };

        task_space.take(dir.map_or(Ok(Vec::new()), spaces::all_in));

        task_space
    }

    /// What a read of the files gave: the spaces, or why there are none.
    pub(super) fn take(&mut self, read: Result<Vec<Space>, String>) {
        self.broken = read.as_ref().err().cloned();
        self.set_spaces(read.unwrap_or_default());
    }

    /// New spaces (the roster's reload, a saved form): the repo's space read again.
    pub(super) fn set_spaces(&mut self, spaces: Vec<Space>) {
        self.spaces = spaces;

        let (Resolved::Stale(repo) | Resolved::Repo(repo)) = &self.resolved;

        self.resolved = Resolved::Stale(repo.clone());
    }

    /// The values of REPO, read once per repo: its git config, 0 git call.
    pub(super) fn resolve(&mut self, repo: Option<&Path>) {
        if matches!(&self.resolved, Resolved::Repo(of) if of.as_deref() == repo) {
            return;
        }

        let same = matches!(&self.resolved, Resolved::Stale(Some(of)) if Some(of.as_path()) == repo);
        let kept = self
            .picked
            .take()
            .filter(|id| same && self.index_of(Some(id)).is_some());

        self.resolved = Resolved::Repo(repo.map(Path::to_path_buf));
        self.found = repo
            .and_then(|repo| spaces::of_dir(&self.spaces, repo))
            .map(|space| space.id.clone());
        self.owner = repo
            .and_then(crate::infra::git::origin_url)
            .and_then(|url| spaces::remote_owner(&url));
        self.picked = kept.or_else(|| self.suggested()).filter(|_| self.found.is_none());
        self.cursor = self.index_of(self.picked.as_deref()).unwrap_or(0);
    }

    /// The only space, else the 1 whose GitHub user is the origin owner.
    fn suggested(&self) -> Option<String> {
        if let [only] = self.spaces.as_slice() {
            return Some(only.id.clone());
        }

        let (_, owner) = self.owner.as_ref()?;

        self.spaces
            .iter()
            .find(|space| space.github.user.eq_ignore_ascii_case(owner))
            .map(|space| space.id.clone())
    }

    fn index_of(&self, id: Option<&str>) -> Option<usize> {
        self.spaces.iter().position(|space| Some(space.id.as_str()) == id)
    }

    /// The thread's space: the repo's, else the pick.
    pub(super) fn thread_space(&self) -> Option<String> {
        self.found.clone().or_else(|| self.picked.clone())
    }

    /// The row `space`: a repo in 0 space while spaces exist.
    pub(super) fn row_shown(&self, repo: bool) -> bool {
        repo && !self.spaces.is_empty() && self.found.is_none()
    }

    /// At the start: the picked space takes REPO (its folder, its unlisted origin owner).
    pub(super) fn adopt(&mut self, repo: &Path) -> Result<(), String> {
        let Some(id) = self.picked.clone().filter(|_| self.found.is_none()) else {
            return Ok(());
        };

        let owner = self.owner.as_ref().map(|(host, name)| (host.as_str(), name.as_str()));

        file::adopt(&self.dir, &id, repo, owner)?;
        self.found = Some(id);
        Ok(())
    }

    fn name_of(&self, id: &str) -> String {
        self.spaces
            .iter()
            .find(|space| space.id == id)
            .map_or_else(|| id.to_string(), |space| space.name.clone())
    }
}

impl App {
    pub(super) fn sync_task_space(&mut self) {
        self.task_space.resolve(self.cfg.repo.as_deref());
    }

    pub(super) fn thread_space(&self) -> Option<String> {
        self.task_space.thread_space()
    }

    pub(super) fn space_row_shown(&self) -> bool {
        self.task_space
            .row_shown(self.repository.repo.is_some() && self.cfg.repo.is_some())
    }

    /// The start waits: Err while the row `space` has 0 pick.
    pub(super) fn space_ready(&mut self) -> Result<(), String> {
        self.sync_task_space();

        if let Some(error) = self.task_space.broken.as_ref().filter(|_| self.cfg.repo.is_some()) {
            return Err(format!("✕ {error} · fix it: this repo's space is unknown"));
        }

        if self.space_row_shown() && self.task_space.picked.is_none() {
            return Err("✕ pick a space · ←→".into());
        }

        Ok(())
    }

    /// The start: the picked space takes the repo (its folder, its unlisted origin owner).
    pub(super) fn space_adopt(&mut self) -> Result<(), String> {
        if !self.space_row_shown() {
            return Ok(());
        }

        let Some(repo) = self.cfg.repo.clone() else {
            return Ok(());
        };

        self.task_space.adopt(&repo)
    }

    /// Keys of the space row: ←→ or space pick, enter picks and goes on; on `+ new space` it opens the form.
    pub(super) fn space_row_key(&mut self, key: KeyEvent) {
        let last = self.task_space.spaces.len();

        match key.code {
            KeyCode::Left | KeyCode::Char('h') => self.task_space.cursor = self.task_space.cursor.saturating_sub(1),
            KeyCode::Right | KeyCode::Char('l') => self.task_space.cursor = (self.task_space.cursor + 1).min(last),
            KeyCode::Up | KeyCode::Char('k') => return self.go_field(-1),
            KeyCode::Enter | KeyCode::Char(' ') if self.task_space.cursor == last => return self.open_space_form(),
            KeyCode::Char(' ') => {}
            KeyCode::Enter => {
                self.pick_space_at_cursor();
                return self.go_field(1);
            }
            KeyCode::Down | KeyCode::Char('j') => return self.go_field(1),
            _ => return,
        }

        self.pick_space_at_cursor();
    }

    /// The space under the row's cursor is the pick (`+ new space`: 0 pick).
    fn pick_space_at_cursor(&mut self) {
        let cursor = self.task_space.cursor;

        self.task_space.picked = self.task_space.spaces.get(cursor).map(|space| space.id.clone());
    }

    fn open_space_form(&mut self) {
        let folder = self.cfg.repo.clone();

        self.task_space.form = Some(SpaceForm::new_with_folder(&self.task_space.dir, folder.as_deref()));
    }

    /// The new space form's keys. False: 0 form open.
    pub(super) fn space_form_key(&mut self, key: KeyEvent) -> bool {
        let Some(form) = self.task_space.form.as_mut() else {
            return false;
        };

        match form.key(key) {
            Some(Exit::Saved(id)) => {
                self.task_space.form = None;
                self.task_space.take(spaces::load(&self.task_space.dir));
                self.sync_task_space();
                self.task_space.picked = Some(id.clone());
                self.task_space.cursor = self.task_space.index_of(Some(&id)).unwrap_or(0);
                self.compose.field = Field::Space;
            }
            Some(Exit::Cancelled) => {
                self.task_space.form = None;
                self.compose.field = Field::Space;
            }
            None => {}
        }

        true
    }

    /// The new space form on AREA. False: 0 form open.
    pub(super) fn draw_space_form(&mut self, frame: &mut Frame, area: Rect) -> bool {
        let Some(form) = self.task_space.form.as_mut() else {
            return false;
        };

        form.draw(frame, area, true);
        true
    }

    /// The repo row's end: the space's name, or `0 space` (yellow) while spaces exist.
    pub(super) fn space_chip(&self) -> Vec<Span<'static>> {
        let space = &self.task_space;
        if space.spaces.is_empty() || self.cfg.repo.is_none() {
            return Vec::new();
        }

        let Some(id) = space.found.as_deref() else {
            return vec![Span::styled("  0 space", theme::fg(theme::pal().yellow))];
        };

        vec![Span::styled(format!("  {}", space.name_of(id)), theme::muted())]
    }

    /// The row `space` and its note: `personal  work  + new space`, `adds dotfiles to personal`.
    pub(super) fn draw_space_row(&self, frame: &mut Frame, area: Rect, label: &str) {
        if area.height == 0 {
            return;
        }

        let on = self.compose.field == Field::Space;
        let space = &self.task_space;
        let mut spans = vec![Span::styled(
            label.to_string(),
            if on { theme::accent_bold() } else { theme::muted() },
        )];

        for (i, listed) in space.spaces.iter().enumerate() {
            let cursor = on && space.cursor == i;
            let picked = space.picked.as_deref() == Some(listed.id.as_str());

            // the cursor: the pill, a space not picked yet too
            spans.push(space_filter::choice_span(&listed.name, picked || cursor, cursor));
            spans.push(Span::raw(" "));
        }

        let new_style = if on && space.cursor == space.spaces.len() {
            theme::pill()
        } else {
            theme::accent()
        };

        spans.push(Span::styled(" + new space ", new_style));
        frame.render_widget(Paragraph::new(Line::from(spans)), Rect { height: 1, ..area });

        let note = Rect {
            y: area.y + 1,
            height: area.height.saturating_sub(1).min(1),
            ..area
        };

        frame.render_widget(
            Paragraph::new(Line::styled(
                self.space_note(usize::from(note.width), label.len() + 1),
                theme::muted(),
            )),
            note,
        );
    }

    /// The origin owner while its space is the pick.
    fn space_suggestion(&self) -> Option<&str> {
        let space = &self.task_space;
        let (_, owner) = space.owner.as_ref()?;

        (space.picked.is_some() && space.suggested() == space.picked).then_some(owner.as_str())
    }

    /// Under the row, WIDTH columns from INDENT on: what the pick does with the repo, then who suggested it.
    fn space_note(&self, width: usize, indent: usize) -> String {
        let space = &self.task_space;
        let folder = self.repository.repo.as_ref().map_or("", |repo| repo.name.as_str());

        let note = match space.picked.as_deref() {
            None => format!("{folder} in 0 space · pick 1 to start"),
            Some(id) => {
                let adds = format!("adds {folder} to {}", space.name_of(id));

                match self.space_suggestion() {
                    Some(owner) => format!("{adds} · suggested by github owner {owner}"),
                    None => adds,
                }
            }
        };

        format!(
            "{:indent$}{}",
            "",
            crate::ui::thread_card::fit(&note, width.saturating_sub(indent))
        )
    }
}

#[cfg(test)]
#[path = "start_screen_task_space_tests.rs"]
pub(crate) mod tests;
