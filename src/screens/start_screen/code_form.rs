//! The new-thread form beside the code tab's editor (alt+1 there): the prompt with the place in
//! the code, the agents, the branch. It is the task of the `new` tab in fewer rows: 1 draft, 1
//! `start`. The thread it starts works in the background, the editor stays.

use super::{App, Field, KeyCode, KeyEvent, KeyModifiers, MAIN_TABS, MouseEvent, MouseEventKind, Position, Rect, Tab};
use crate::domain::threads;
use crate::features::code::{self, Known, Place};
use crate::infra::sandbox::Tier;
use std::sync::mpsc::{Receiver, TryRecvError};

/// The selected lines that go into the message as text; more: their place alone.
const QUOTED_LINES: usize = 200;

#[derive(Default)]
pub(super) struct CodeForm {
    pub(super) open: bool,
    /// alt+2 took the draft to the full form: alt+1 there brings it back.
    back: bool,
    /// The lines the owner asks about.
    pub(super) place: Option<Place>,
    asked: Asked,
    /// The agents' list is open, next to the form.
    pub(super) agents: bool,
    pub(super) regions: FormRegions,
}

/// The question to the editor for the place in front of the owner.
#[derive(Default)]
enum Asked {
    #[default]
    Not,
    /// At the next draw, once the editor has its size beside the form.
    Next,
    Waiting(Receiver<Known>),
}

/// Where the last draw put the form (the mouse).
#[derive(Default)]
pub(super) struct FormRegions {
    pub(super) form: Rect,
    /// The agents' list, also while it is closed.
    pub(super) list: Rect,
    pub(super) prompt: Rect,
    pub(super) agents: Rect,
    /// Empty while the repo has a space.
    pub(super) space: Rect,
    pub(super) branch: Rect,
    pub(super) start: Rect,
}

impl App {
    /// The form is on screen: the code tab shows it.
    pub(super) fn form_shown(&self) -> bool {
        self.code_form.open && self.compose.screen == super::Screen::Pick && self.tab == Tab::Code
    }

    /// The form has the keys.
    pub(super) fn form_keys(&self) -> bool {
        self.form_shown() && !self.tabs_focus && self.overlays.modal.is_none() && !self.threads_popup_open()
    }

    /// The form opens with the keys in its prompt; the editor is asked for the place in front of
    /// the owner at the next draw (`ask_code_place`).
    pub(super) fn open_code_form(&mut self) {
        self.show_code_form();

        self.code_form.place = None;
        self.code_form.asked = Asked::Next;

        // a task under way keeps its branch; a new one starts where the owner works
        if self.compose.prompt.is_empty() {
            self.work_in_editor_checkout();
        }
    }

    fn show_code_form(&mut self) {
        self.code_form.open = true;
        self.code_form.back = false;
        self.compose.field = Field::Prompt;
        self.close_agents_list();
        self.load_task_sequences();
    }

    pub(super) fn close_code_form(&mut self) {
        self.code_form.open = false;
        self.code_form.asked = Asked::Not;
        self.close_agents_list();
        self.drop_unsaved_question();
        self.overlays.last_esc = None;
    }

    /// The draft moves with the owner between the 2 forms: TO the tab that shows next.
    pub(super) fn carry_code_form(&mut self, to: Tab) {
        self.drop_unsaved_question();

        if to == Tab::Code && self.code_form.back {
            self.show_code_form();
            return;
        }

        // alt+1 over it (the threads, the quick menu): back to the editor
        if self.form_shown() {
            self.close_code_form();
            self.code_form.back = to == Tab::New;
        }
    }

    /// The repo of the editor, its current branch (0 git repo: its dir).
    fn work_in_editor_checkout(&mut self) {
        let dir = self.code_tab.dir.clone();
        let root = threads::repo_root(&dir);

        if root.is_none() {
            self.compose.target = Some(super::Target::Dir(dir.display().to_string()));
            return;
        }

        if root != self.cfg.repo {
            self.set_repo(super::repo_pick::Entry {
                name: String::new(),
                path: dir,
                git: true,
                clone: None,
            });
        }

        self.compose.target = None;
        self.repository.where_i = 0;
    }

    /// The place in front of the owner, asked once the editor got its size beside the form: a
    /// screen kept for the question at the old size would show cut off.
    pub(super) fn ask_code_place(&mut self) {
        if !matches!(self.code_form.asked, Asked::Next) {
            return;
        }

        self.code_form.asked = code::with(&self.code_tab.dir, |session| session.know())
            .flatten()
            .map_or(Asked::Not, Asked::Waiting);
    }

    /// The editor's answer. True: the form shows it.
    pub(super) fn poll_code_form(&mut self) -> bool {
        let Asked::Waiting(asked) = &self.code_form.asked else {
            return false;
        };

        match asked.try_recv() {
            Ok(known) => self.code_form.place = known.place,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {}
        }

        self.code_form.asked = Asked::Not;

        true
    }

    /// A key while the form has them. False: codehead's (the other tabs, ctrl+c).
    pub(super) fn code_form_key(&mut self, key: KeyEvent) -> bool {
        if !self.form_keys() {
            return false;
        }

        let tab = code::tab_key(&key, MAIN_TABS.len());
        let quits = key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
        if quits || tab.is_some_and(|tab| tab != 1) {
            return false;
        }

        self.overlays.last_esc = None;

        if tab == Some(1) {
            self.close_code_form();
        } else if self.code_form.agents {
            self.agents_list_key(key);
        } else {
            self.form_field_key(key);
        }

        true
    }

    fn form_field_key(&mut self, key: KeyEvent) {
        let on_agents = self.compose.field == Field::Agents;
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);

        match key.code {
            KeyCode::Esc => self.close_code_form(),
            KeyCode::Tab => self.step_form_field(1),
            KeyCode::BackTab => self.step_form_field(-1),
            KeyCode::Enter | KeyCode::Char(' ') if on_agents && plain => self.open_agents_list(),
            KeyCode::Up if on_agents => self.go_field(-1),
            KeyCode::Down if on_agents => self.go_field(1),
            KeyCode::Char(_) | KeyCode::Left | KeyCode::Right | KeyCode::Backspace if on_agents && plain => {}
            _ => self.compose_key(key),
        }
    }

    /// Tab: round the form's fields.
    fn step_form_field(&mut self, delta: isize) {
        let fields = self.fields();
        let at = fields
            .iter()
            .position(|field| *field == self.compose.field)
            .unwrap_or(0) as isize;

        self.compose.field = fields[(at + delta).rem_euclid(fields.len() as isize) as usize];
    }

    /// A key of the open agents list: the sidebar's, the keys stay in the list.
    fn agents_list_key(&mut self, key: KeyEvent) {
        let filtered = !self.compose.sidebar.agent_filter.is_empty();

        let closes = match key.code {
            KeyCode::Esc => !filtered,
            KeyCode::Enter => key.modifiers.is_empty(),
            KeyCode::Right | KeyCode::Tab | KeyCode::BackTab => true,
            _ => false,
        };

        if closes {
            self.close_agents_list();
            return;
        }

        self.compose_key(key);

        if self.code_form.agents {
            self.compose.field = Field::Agents;
        }
    }

    fn open_agents_list(&mut self) {
        let first = self.compose.picks.first();
        let picked = self
            .agent_list
            .agents
            .iter()
            .position(|agent| Some(&agent.name) == first);

        self.compose.pick_cursor = picked.unwrap_or(0);
        self.compose.field = Field::Agents;
        self.compose.sidebar.rect = self.code_form.regions.list;
        self.code_form.agents = true;
    }

    fn close_agents_list(&mut self) {
        self.code_form.agents = false;
        self.compose.sidebar.agent_filter.clear();
        self.compose.sidebar.rect = Rect::default();
    }

    /// A mouse event while the form shows. A press in the editor closes the form and is the
    /// editor's; the wheel there scrolls it. True: the form took EVENT.
    pub(super) fn code_form_mouse(&mut self, event: MouseEvent, at: Position, down: bool) -> bool {
        if !self.form_shown() {
            return false;
        }

        // the new space form over both: keys only
        if self.task_space.form.is_some() {
            return true;
        }

        if self.menus_wheel(event) || super::mouse_compose::mouse_compose_menus(self, at, down) {
            return true;
        }

        if self.sidebar_mouse(event, at, down) {
            self.compose.field = Field::Agents;
            return true;
        }

        let press = matches!(event.kind, MouseEventKind::Down(_));
        let dragged = matches!(event.kind, MouseEventKind::Drag(_) | MouseEventKind::Up(_));
        let inside = self.code_form.regions.form.contains(at);

        if press && !inside && self.code_tab.area.contains(at) {
            self.close_code_form();
        }

        if !inside && !dragged {
            return false;
        }

        if down {
            self.press_form(at);
        }

        self.compose.prompt.mouse(event);

        if let Some(chars) = self.compose.prompt.copied.take() {
            self.toast(format!("copied {chars} chars"), false);
        }

        true
    }

    fn press_form(&mut self, at: Position) {
        self.tabs_focus = false;
        self.close_agents_list();

        let regions = &self.code_form.regions;

        if regions.agents.contains(at) {
            self.open_agents_list();
        } else if regions.space.contains(at) {
            self.compose.field = Field::Space;
        } else if regions.branch.contains(at) {
            self.compose.field = Field::Where;
            self.open_where();
        } else if regions.start.contains(at) {
            self.start();
        } else if regions.prompt.contains(at) {
            self.compose.field = Field::Prompt;
        }
    }

    /// The thread runs: the owner stays in the editor, the form is empty for the next task.
    pub(crate) fn handed_off(&mut self, agents: &[String], note: Option<String>) {
        let key = crate::infra::config::sidebar_key().label;
        let working = format!("{} on it · {key}: threads", agents.join(", "));
        let file = self.code_form.place.as_ref().map(|place| place.file.clone());

        code::with(&self.code_tab.dir, |session| session.watch_from(file.as_deref()));
        self.close_code_form();
        self.toast(note.unwrap_or(working), false);
    }

    /// The form started the thread on screen: 0 switch to it.
    pub(crate) fn hands_off(&self) -> bool {
        self.form_shown()
    }

    /// Where the thread runs: the owner's device; the form beside the editor: this machine.
    pub(super) fn start_device(&self) -> Option<Tier> {
        if self.form_shown() {
            let remote = !matches!(crate::infra::sandbox::tier(), Tier::Os | Tier::Off);

            return remote.then_some(Tier::Os);
        }

        self.compose.sidebar.device.as_deref().and_then(Tier::parse)
    }

    /// The place in the code for the agents: the file, the lines, the selected text.
    pub(super) fn place_message(&self) -> Option<String> {
        let place = self.code_form.place.as_ref()?;
        let same_repo = threads::repo_root(&self.code_tab.dir) == self.cfg.repo;

        let file = if same_repo {
            place.file.clone()
        } else {
            self.code_tab.dir.join(&place.file).display().to_string()
        };

        if place.text.trim().is_empty() {
            return Some(format!("My cursor is at `{file}:{}`.", place.first));
        }

        let lines = format!("My selection: `{file}:{}-{}`", place.first, place.last);
        if place.text.lines().count() > QUOTED_LINES {
            return Some(lines);
        }

        // a longer fence than any in the text
        let ticks = place
            .text
            .split(|letter| letter != '`')
            .map(str::len)
            .max()
            .unwrap_or(0);
        let fence = "`".repeat(ticks.max(2) + 1);

        Some(format!(
            "{lines}\n{fence}\n{}\n{fence}",
            place.text.trim_end_matches('\n')
        ))
    }
}
