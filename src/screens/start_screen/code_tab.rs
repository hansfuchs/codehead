//! The code tab: the editor of the start dir's checkout over the whole body, 0 LLM. It shares
//! the editor of the thread view's code tab (1 per checkout, `features::code`).

use super::{App, Frame, KeyCode, KeyEvent, MAIN_TABS, MouseEvent, MouseEventKind, Paragraph, Rect, Tab, theme};
use crate::features::code;
use ratatui::layout::Margin;
use ratatui::widgets::Wrap;
use std::path::{Path, PathBuf};

/// The editor for checkout DIR at a target (file, line): the setting's; tests: a fake.
pub(super) type Resolve = fn(&Path, Option<(&Path, u32)>) -> Option<code::Editor>;

pub(super) struct CodeTab {
    /// The top of the start dir's checkout.
    pub(super) dir: PathBuf,
    /// The tab starts its editor once it shows: off after that try, so an editor the owner quit
    /// stays quit (enter starts it again).
    pub(super) auto: bool,
    /// Its editor waits for the owner's yes to the repo's config: the tab shows the question.
    blocked: Option<Box<code::Blocked>>,
    /// The editor as drawn (0: none this frame).
    pub(super) area: Rect,
    /// The setting's editor (tests: 0 editor, 0 real program spawned).
    pub(super) resolve: Resolve,
    /// The cursor shape last sent to the terminal (0: its own).
    sent: u8,
}

impl CodeTab {
    pub(super) fn new(cwd: &Path) -> Self {
        Self {
            dir: crate::screens::thread_view::workspot::top(cwd),
            auto: true,
            blocked: None,
            area: Rect::default(),
            resolve: code::configured,
            sent: 0,
        }
    }
}

impl App {
    /// The start: the code tab, its editor with the keys.
    pub(crate) fn open_code_tab(&mut self) {
        self.switch_tab(Tab::Code);
        self.tabs_focus = false;
    }

    /// A plain start shows the code tab: an editor is there, and a thread (a first run starts on
    /// the new-thread form).
    pub(crate) fn starts_on_code(&self) -> bool {
        !self.compose.first_run && (self.code_tab.resolve)(&self.code_tab.dir, None).is_some()
    }

    /// The code tab's editor has the keys: its tab, 0 overlay, 0 tabs row, 0 sidebar keys.
    pub(super) fn editor_keys(&self) -> bool {
        self.compose.screen == super::Screen::Pick
            && self.tab == Tab::Code
            && !self.tabs_focus
            && !self.sidebar_keys()
            && self.overlays.modal.is_none()
            && self.overlays.menu.is_none()
            && self.overlays.ctx.is_none()
            && self.overlays.notes_panel.is_none()
            && code::live(&self.code_tab.dir)
    }

    /// A key for the editor: every key but codehead's (`host_key`);
    /// alt+1 / F1 hands the keys to the tabs row (a thread's alt+1 swap), alt+1 there back to the
    /// editor. True: the editor's.
    pub(super) fn editor_key(&mut self, key: KeyEvent) -> bool {
        if !self.editor_keys() {
            return false;
        }

        if code::tab_key(&key, MAIN_TABS.len()) == Some(1) {
            self.tabs_focus = true;
            return true;
        }

        if code::host_key(&key, MAIN_TABS.len()) {
            return false;
        }

        code::with(&self.code_tab.dir, |session| session.key(key));

        true
    }

    /// A key of the tab while 0 editor runs: enter starts it. While the tab shows the question
    /// about the repo's config, that is the yes.
    pub(super) fn code_key(&mut self, key: KeyEvent) {
        if key.code != KeyCode::Enter {
            return;
        }

        self.code_tab.auto = true;

        if let Some(Err(error)) = self.code_tab.blocked.take().map(|blocked| blocked.allow()) {
            self.toast(format!("code tab: {error}"), true);
        }
    }

    /// The editor in AREA: started when the tab shows (once), else a line on how to start it.
    pub(super) fn draw_code_tab(&mut self, frame: &mut Frame, area: Rect) {
        self.code_tab.area = area;
        let dir = self.code_tab.dir.clone();

        if self.code_tab.auto && !code::live(&dir) {
            self.code_tab.auto = false;
            self.start_code_editor(area);
        }

        let focused = self.editor_keys();

        let cursor = code::with(&dir, |session| {
            session.focus(focused);
            session.draw(frame.buffer_mut(), area)
        });

        let Some(cursor) = cursor else {
            let text = self.code_tab.blocked.as_ref().map_or_else(
                || "0 editor runs · enter: start it · settings: code_editor".to_string(),
                |blocked| blocked.line("enter"),
            );
            let lines = Paragraph::new(text).style(theme::muted()).wrap(Wrap { trim: true });

            frame.render_widget(lines, area.inner(Margin::new(1, 0)));
            self.send_code_cursor(0);
            return;
        };

        match cursor.filter(|_| focused) {
            Some(cursor) => {
                frame.set_cursor_position(cursor);
                self.send_code_cursor(code::with(&dir, |session| session.cursor_shape()).unwrap_or(0));
            }
            None => self.send_code_cursor(0),
        }
    }

    fn start_code_editor(&mut self, area: Rect) {
        let editor = (self.code_tab.resolve)(&self.code_tab.dir, None);

        if editor.is_none() && crate::infra::config::code_editor() != "off" {
            self.toast(code::no_editor(), true);
        }

        let Some(editor) = editor else { return };

        self.code_tab.blocked = None;

        match code::start(&self.code_tab.dir, editor, area.width, area.height) {
            Ok(()) => {}
            Err(code::Refused::Config(blocked)) => self.code_tab.blocked = Some(blocked),
            Err(code::Refused::Failed(error)) => self.toast(format!("code tab: {error}"), true),
        }
    }

    /// The terminal's cursor takes the editor's SHAPE while it has the keys (Neovim: a beam in
    /// insert mode), its own (0) else.
    fn send_code_cursor(&mut self, shape: u8) {
        if shape == self.code_tab.sent {
            return;
        }

        self.code_tab.sent = shape;

        crate::infra::terminal::cursor_shape(shape);
    }

    /// A mouse event on the editor, or of a drag that began in it: the editor's, the keys to
    /// it. True: it took EVENT.
    pub(super) fn code_mouse(&mut self, event: MouseEvent) -> bool {
        // another tab or the new-thread form over it: a hidden editor takes 0 clicks
        if self.compose.screen != super::Screen::Pick || self.tab != Tab::Code {
            return false;
        }

        let area = self.code_tab.area;
        let at = ratatui::layout::Position::new(event.column, event.row);
        let press = matches!(event.kind, MouseEventKind::Down(_));

        let held = code::with(&self.code_tab.dir, |session| {
            session.held &= !press;
            session.held
        });
        if !held.is_some_and(|held| held || area.contains(at)) {
            return false;
        }

        if press {
            self.tabs_focus = false;
            self.thread_list.sidebar.keys = false;
        }

        code::with(&self.code_tab.dir, |session| session.mouse(event, area));

        true
    }

    /// TEXT pasted into the editor while it has the keys. True: the editor's.
    pub(super) fn code_paste(&mut self, text: &str) -> bool {
        self.editor_keys() && code::with(&self.code_tab.dir, |session| session.paste(text)).is_some()
    }

    /// Editors that ended: this tab's says how to start it again.
    pub(super) fn poll_code(&mut self) -> bool {
        let ended = code::reap();
        let failure = code::take_failure();

        if let Some((_, name)) = ended.iter().find(|(dir, _)| *dir == self.code_tab.dir) {
            self.toast(format!("{name} ended · enter: start it again"), false);
        }

        if let Some(error) = &failure {
            self.toast(format!("code tab: {error}"), true);
        }

        !ended.is_empty() || failure.is_some()
    }
}
