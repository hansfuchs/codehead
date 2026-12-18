//! The space of the new thread: the repo's (its folder or its origin owner), else the owner's
//! pick on the row `space` (only for a repo in 0 space while spaces exist). The pick takes the
//! repo into the space at the start; `+ new space` opens the new space form with its folder.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::{App, Field, KeyCode, KeyEvent};
use crate::domain::spaces::{self, Space, file};
use crate::features::settings::spaces::{Exit, SpaceForm};
use crate::ui::{space_filter, theme};

pub(super) struct TaskSpace {
    /// The spaces dir (tests: a temp dir).
    pub(super) dir: PathBuf,
    /// The spaces, loaded with the roster (tests: the ones the test sets).
    pub(super) spaces: Vec<Space>,
    /// The repo of the values below, and whether they are to be read again (0 read yet, new spaces).
    repo: Option<PathBuf>,
    stale: bool,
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
        let spaces = dir.map_or_default(spaces::all_in);

        Self {
            dir: dir.map_or_else(spaces::dir, Path::to_path_buf),
            spaces,
            repo: None,
            stale: true,
            found: None,
            owner: None,
            picked: None,
            cursor: 0,
            form: None,
        }
    }

    /// New spaces (the roster's reload, a saved form): the repo's space read again.
    pub(super) fn set_spaces(&mut self, spaces: Vec<Space>) {
        self.spaces = spaces;
        self.stale = true;
    }

    /// The form starts over: 0 pick of the owner.
    pub(super) fn reset(&mut self) {
        self.picked = None;
        self.stale = true;
    }

    /// The owner's pick SPACE, while the repo is in 0 space and SPACE exists.
    pub(super) fn pick(&mut self, space: &str) {
        let Some(at) = self.index_of(Some(space)).filter(|_| self.found.is_none()) else {
            return;
        };

        self.picked = Some(space.to_string());
        self.cursor = at;
    }

    /// The values of REPO, read once per repo: its git config, 0 git call. New spaces keep the pick.
    pub(super) fn resolve(&mut self, repo: Option<&Path>) {
        let same = self.repo.as_deref() == repo;
        if same && !self.stale {
            return;
        }

        let kept = self
            .picked
            .take()
            .filter(|id| same && self.index_of(Some(id)).is_some());

        self.repo = repo.map(Path::to_path_buf);
        self.stale = false;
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

    pub(super) fn name_of(&self, id: &str) -> String {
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

    /// The row `space`: its picks, enter on a space goes on, ↑↓ leave the row.
    pub(super) fn space_row_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Up => self.go_field(-1),
            KeyCode::Down => self.go_field(1),
            KeyCode::Enter if self.task_space.cursor < self.task_space.spaces.len() => {
                self.space_pick_key(key);
                self.go_field(1);
            }
            _ => self.space_pick_key(key),
        }
    }

    /// ←→ pick a space, space and enter the one under the cursor; on `+ new space`: its form.
    pub(super) fn space_pick_key(&mut self, key: KeyEvent) {
        let cursor = self.task_space.cursor;

        match key.code {
            KeyCode::Left => self.task_space.cursor = cursor.saturating_sub(1),
            KeyCode::Right => {
                self.task_space.cursor = (cursor + 1).min(self.task_space.spaces.len());
            }
            KeyCode::Enter | KeyCode::Char(' ') => return self.click_space(cursor),
            _ => return,
        }

        self.pick_space_at_cursor();
    }

    /// Space I of the row is the pick; past the last: `+ new space` opens its form.
    pub(super) fn click_space(&mut self, i: usize) {
        self.task_space.cursor = i;

        if i == self.task_space.spaces.len() {
            self.open_space_form();
        } else {
            self.pick_space_at_cursor();
        }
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
                self.task_space
                    .set_spaces(spaces::load(&self.task_space.dir).unwrap_or_default());
                self.sync_task_space();
                self.task_space.pick(&id);
                self.back_to_space();
            }
            Some(Exit::Cancelled) => {
                self.task_space.form = None;
                self.back_to_space();
            }
            None => {}
        }

        true
    }

    /// The keys on the spaces again: the row `space` (its repo is in a space now: the repo row),
    /// or its line in the short form.
    fn back_to_space(&mut self) {
        if self.compose.simple {
            self.focus_start_line(super::start_lines::Step::Space);
        } else if self.space_row_shown() {
            self.compose.field = Field::Space;
        } else {
            self.compose.field = Field::Repo;
        }
    }

    /// The new space form on AREA. False: 0 form open.
    pub(super) fn draw_space_form(&mut self, frame: &mut Frame, area: Rect) -> bool {
        let Some(form) = self.task_space.form.as_mut() else {
            return false;
        };

        form.draw(frame, area, true);
        true
    }

    /// The repo row's end: `work`, `0 space` (yellow) while
    /// spaces exist.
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
    pub(super) fn draw_space_row(&self, frame: &mut Frame, area: Rect) {
        if area.height == 0 {
            return;
        }

        let on = self.compose.field == Field::Space;
        let space = &self.task_space;
        let mut spans = vec![Span::styled(
            " space  ",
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
            Paragraph::new(Line::styled(self.space_note(usize::from(note.width)), theme::muted())),
            note,
        );
    }

    /// The origin owner while its space is the pick.
    fn space_suggestion(&self) -> Option<&str> {
        let space = &self.task_space;
        let (_, owner) = space.owner.as_ref()?;

        (space.picked.is_some() && space.suggested() == space.picked).then_some(owner.as_str())
    }

    /// Under the row in WIDTH columns, from the value column on: what the pick does with the repo
    /// (named as on the repo row), then who suggested it; `…` at the cut.
    fn space_note(&self, width: usize) -> String {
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
            "         {}",
            crate::ui::thread_card::fit(&note, width.saturating_sub(9))
        )
    }
}

#[cfg(test)]
#[path = "start_screen_task_space_tests.rs"]
pub(crate) mod tests;
