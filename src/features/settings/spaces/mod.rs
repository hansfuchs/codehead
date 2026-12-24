//! The spaces of the settings: a rail entry and a page per space, and the `+ new space` form.

mod draw;
mod editor;
mod editor_draw;
mod editor_key;
mod form;
mod hints;
mod lines;
mod sign_in;

use std::collections::HashMap;
use std::path::PathBuf;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent};

use editor::{Editor, Note, PAGE_ROWS, Step};
pub(crate) use form::{Exit, SpaceForm};
use lines::SubLine;
pub(crate) use sign_in::SignIn;

use crate::domain::spaces::{self, Space, file};
use crate::engine::roster::Agent;

pub(crate) struct SpacesTab {
    dir: PathBuf,
    pub(crate) spaces: Vec<Space>,
    /// Why the spaces do not load ("": they do).
    error: String,
    /// The open entry: a space's index, `spaces.len()` for `+ new space`.
    pub(crate) open: usize,
    page: Option<Editor>,
    pub(crate) form: Option<SpaceForm>,
    /// `d` once on the rail: the 2nd deletes.
    armed: bool,
    /// The rail's last word on a delete: `✕ work has 4 threads`, then their titles.
    rail_note: Vec<String>,
    /// A sign-in of the page the screen runs next, the one it runs.
    sign_in: Option<SignIn>,
    waiting: Option<SignIn>,
    /// Per space id: its subscriptions' lines (their files read once per visit).
    subs: HashMap<String, Vec<SubLine>>,
    agents: Option<Vec<Agent>>,
}

impl SpacesTab {
    /// The spaces of the config dir, the shipped ones written first when it has 0 dir.
    pub(crate) fn shipped() -> Self {
        let _ = spaces::all();

        Self::new(spaces::dir())
    }

    pub(crate) fn new(dir: PathBuf) -> Self {
        let mut tab = Self {
            dir,
            spaces: Vec::new(),
            error: String::new(),
            open: 0,
            page: None,
            form: None,
            armed: false,
            rail_note: Vec::new(),
            sign_in: None,
            waiting: None,
            subs: HashMap::new(),
            agents: None,
        };

        tab.reload();
        tab
    }

    /// The files read again (another thread or `codehead space` may have written them).
    pub(crate) fn reload(&mut self) {
        match spaces::load(&self.dir) {
            Ok(found) => {
                self.spaces = found;
                self.error.clear();
            }
            Err(error) => {
                self.spaces.clear();
                self.error = error;
            }
        }

        self.subs.clear();
        self.agents = None;

        if self.form.is_some() {
            self.open = self.spaces.len();
            return;
        }

        self.open(self.open.min(self.spaces.len()));
    }

    /// The rail's entries: each space (its name), then `+ new space` (true).
    pub(crate) fn entries(&self) -> Vec<(String, bool)> {
        self.spaces
            .iter()
            .map(|space| (space.name.clone(), false))
            .chain([("+ new space".to_string(), true)])
            .collect()
    }

    /// Entry AT opens: a space's page (0 input), or the `+ new space` page.
    pub(crate) fn open(&mut self, at: usize) {
        if at == self.open && self.form.is_some() {
            return;
        }

        if at != self.open {
            self.rail_note.clear();
        }

        self.open = at;
        self.armed = false;

        if let Some(mut form) = self.form.take() {
            form.cancel();
        }

        self.page = self.spaces.get(at).cloned().map(|space| self.page_of(space));
    }

    fn page_of(&mut self, space: Space) -> Editor {
        let subs = self
            .subs
            .entry(space.id.clone())
            .or_insert_with(|| lines::sub_lines(&space))
            .clone();
        let agents = self.agents.get_or_insert_with(crate::engine::roster::active);
        let counts = lines::agents_of(&space.id, agents, &self.spaces);
        let mut page = Editor::new(space, &PAGE_ROWS, subs);

        page.agents = counts;
        page.free = lines::free_subscriptions(&self.dir, &self.spaces);

        page
    }

    /// → or enter on the rail: the page takes the keys; on `+ new space` the form opens.
    pub(crate) fn enter(&mut self) {
        self.rail_note.clear();

        if self.open >= self.spaces.len() && self.form.is_none() {
            self.form = Some(SpaceForm::new(&self.dir));
        }
    }

    /// A key on the rail while a space is open: `d d` deletes it. true: used.
    pub(crate) fn rail_key(&mut self, key: KeyEvent) -> bool {
        let Some(space) = self.spaces.get(self.open).cloned() else {
            return false;
        };

        if key.code != KeyCode::Char('d') {
            self.armed = false;
            return false;
        }

        if !std::mem::take(&mut self.armed) {
            self.armed = true;
            self.rail_note = vec![format!("d again · delete {}", space.name)];
            return true;
        }

        let threads: Vec<String> = crate::engine::store::all()
            .into_iter()
            .filter(|thread| thread.space.as_deref() == Some(space.id.as_str()))
            .map(|thread| thread.title)
            .collect();

        self.rail_note = if threads.is_empty() {
            self.delete(&space)
        } else {
            let head = format!(
                "✕ {} has {}",
                space.name,
                crate::domain::naming::counted(threads.len(), "thread")
            );

            std::iter::once(head).chain(threads).collect()
        };

        true
    }

    fn delete(&mut self, space: &Space) -> Vec<String> {
        if let Err(error) = file::remove(&self.dir, &space.id) {
            return vec![format!("✕ {error}")];
        }

        self.reload();
        vec![format!("deleted · spaces/{}.toml", space.id)]
    }

    /// A key on the page or form. false: the keys go back to the rail.
    pub(crate) fn key(&mut self, key: KeyEvent) -> bool {
        if let Some(form) = self.form.as_mut() {
            let exit = form.key(key);

            self.form_ended(exit);
            return true;
        }

        if key.code == KeyCode::Char('r') && key.modifiers.contains(KeyModifiers::CONTROL) && !self.holds_esc() {
            self.reload();
            self.page.iter_mut().for_each(|page| page.done("reloaded"));
            return true;
        }

        if self.page.is_none() && key.code == KeyCode::Enter {
            self.enter();
        }

        let Some(page) = self.page.as_mut() else {
            return !matches!(
                key.code,
                KeyCode::Up | KeyCode::Left | KeyCode::Esc | KeyCode::Char('k')
            );
        };

        page.note = Note::default();
        let step = page.key(key);

        self.page_step(step)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) {
        if let Some(form) = self.form.as_mut() {
            let exit = form.mouse(event);

            self.form_ended(exit);
            return;
        }

        if let Some(page) = self.page.as_mut() {
            let step = page.mouse(event);

            self.page_step(step);
        }
    }

    /// The form ended with EXIT: saved → its page, cancelled → `+ new space`.
    fn form_ended(&mut self, exit: Option<Exit>) {
        let Some(exit) = exit else {
            return;
        };

        self.form = None;
        self.reload();

        if let Exit::Saved(id) = exit {
            let at = self.spaces.iter().position(|space| space.id == id).unwrap_or(self.open);

            self.open(at);
            self.rail_note = vec![format!("saved · spaces/{id}.toml")];
        }
    }

    /// STEP of the page. false: back to the rail.
    fn page_step(&mut self, step: Step) -> bool {
        // a click on a sign-in applied the open input: written before the screen suspends
        if matches!(step, Step::SignIn(_) | Step::Renew(_)) && self.unsaved() {
            self.write();
        }

        match step {
            Step::Up | Step::Back => return false,
            Step::Changed => self.write(),
            Step::SignIn(provider) => self.start_sign_in(provider),
            Step::Renew(key) => self.renew(&key),
            Step::Stay | Step::Save | Step::Cancel => {}
        }

        true
    }

    /// The page's space differs from its file.
    fn unsaved(&self) -> bool {
        self.page
            .as_ref()
            .zip(self.spaces.get(self.open))
            .is_some_and(|(page, saved)| page.space != *saved)
    }

    /// The page's space into its file; refused: the space as it was, the error in the last row.
    fn write(&mut self) {
        let (Some(page), Some(before)) = (self.page.as_mut(), self.spaces.get(self.open)) else {
            return;
        };

        if let Err(error) = file::save(&self.dir, before, &page.space) {
            page.space = before.clone();
            page.refresh();
            page.error(format!("✕ {error}"));
            return;
        }

        if page.note.text.is_empty() {
            page.done(format!("saved · spaces/{}.toml", page.space.id));
        }

        self.subs.insert(page.space.id.clone(), page.subs.clone());
        self.spaces[self.open] = page.space.clone();
    }

    fn others(&self) -> Vec<Space> {
        self.spaces
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != self.open)
            .map(|(_, space)| space.clone())
            .collect()
    }

    fn start_sign_in(&mut self, provider: &str) {
        let Some(space) = self.spaces.get(self.open) else {
            return;
        };

        let all: Vec<&Space> = self.spaces.iter().collect();

        self.sign_in = Some(SignIn {
            provider: provider.to_string(),
            name: sign_in::account_name(provider, &space.id, &all),
            new: true,
        });
    }

    fn renew(&mut self, key: &str) {
        self.sign_in = sign_in::renewal(key);

        if self.sign_in.is_none()
            && let Some(page) = self.page.as_mut()
        {
            page.error(format!("✕ {key} is the default login · sign in with {key} itself"));
        }
    }

    /// The sign-in the screen runs next: the TUI suspends for `codehead account add`.
    pub(crate) fn take_sign_in(&mut self) -> Option<SignIn> {
        if let Some(form) = self.form.as_mut() {
            return form.take_sign_in();
        }

        let sign_in = self.sign_in.take()?;

        self.waiting = Some(sign_in.clone());
        Some(sign_in)
    }

    /// The sign-in of NAME of PROVIDER ended (CAUSE: why the command failed).
    pub(crate) fn sign_in_ended(&mut self, provider: &str, name: &str, cause: Option<String>) {
        if let Some(form) = self.form.as_mut() {
            form.sign_in_ended(provider, name, cause);
            return;
        }

        let Some(sign_in) = self
            .waiting
            .take()
            .filter(|sign_in| sign_in.provider == provider && sign_in.name == name)
        else {
            return;
        };

        let others = self.others();

        let Some(page) = self.page.as_mut() else {
            return;
        };

        if page.signed_in(&sign_in, cause, &others) {
            self.write();
        } else if let Some(page) = self.page.as_ref() {
            self.subs.insert(page.space.id.clone(), page.subs.clone());
        }
    }

    pub(crate) fn paste(&mut self, text: &str) {
        if let Some(form) = self.form.as_mut() {
            form.paste(text);
        } else if let Some(page) = self.page.as_mut() {
            page.paste(text);
        }
    }

    /// An esc closes something here: an input, the form.
    pub(crate) fn holds_esc(&self) -> bool {
        self.form.is_some() || self.page.as_ref().is_some_and(|page| page.input.is_some())
    }

    /// Keys of the help bar: the rail's (RAIL) or the page's / form's.
    pub(crate) fn help(&self, rail: bool) -> &'static [(&'static str, &'static str)] {
        match (rail, &self.form, &self.page) {
            (true, _, Some(_)) => &[("↑↓", "space"), ("enter", "open"), ("d d", "delete")],
            (true, _, None) => &[("↑↓", "section"), ("enter", "new space")],
            (false, Some(form), _) => form.editor.help(true),
            (false, None, Some(page)) => page.help(false),
            (false, None, None) => &[("enter", "new space"), ("esc", "rail")],
        }
    }
}

#[cfg(test)]
#[path = "settings_spaces_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "settings_spaces_form_tests.rs"]
mod form_tests;
