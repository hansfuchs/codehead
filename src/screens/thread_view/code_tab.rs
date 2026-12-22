use super::{
    Frame, KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind, Pane, Path, PathBuf, Rect, Region, View,
};
use crate::features::code;
use crate::screens::code_panes::CodePanes;
use ratatui::layout::Margin;
use ratatui::widgets::{Paragraph, Wrap};

/// The editor for checkout DIR at a target (file, line): the setting's; tests: a fake.
pub(super) type Resolve = fn(&Path, Option<(&Path, u32)>) -> Option<code::Editor>;

/// The code tab's editor as a view sees it: the checkout it works on, the one it is about to start.
pub(super) struct CodeTab {
    /// The top of the thread's checkout: 1 editor per checkout, shared by its threads.
    pub(super) dir: PathBuf,
    /// Starts at the next draw: only there is its size known.
    pending: Option<code::Editor>,
    /// The host still makes the thread's worktree: `dir` is not the thread's yet.
    pub(super) waiting: bool,
    /// The chat and the terminals beside the editor.
    pub(super) side: CodePanes,
    /// Its editor waits for the owner's yes to the repo's config: the tab shows the question.
    pub(super) blocked: Option<Box<code::Blocked>>,
    /// The tab starts its editor once it shows; off after that try, so an editor the owner quit stays quit.
    auto: bool,
    /// The setting's editor (tests: 0 editor, 0 real program spawned).
    pub(super) resolve: Resolve,
    /// The cursor shape (DECSCUSR) the editor asks for in this frame, while it has the keys.
    pub(super) shape: Option<u8>,
    /// The cursor shape last sent to the terminal (0: its own).
    sent: u8,
}

fn worktree_pending(thread: Option<&crate::engine::store::Thread>) -> bool {
    thread.is_some_and(|thread| thread.worktree_pending.is_some())
}

impl CodeTab {
    pub(super) fn new(id: &str, cwd: &Path) -> Self {
        Self {
            dir: super::workspot::top(cwd),
            pending: None,
            waiting: worktree_pending(crate::engine::store::load(id).as_ref()),
            side: CodePanes::default(),
            blocked: None,
            auto: true,
            resolve: code::configured,
            shape: None,
            sent: 0,
        }
    }
}

impl View {
    /// The code tab shows the editor: it runs, starts, or restarts.
    pub(super) fn code_shown(&self) -> bool {
        self.panes.code.pending.is_some() || code::live(&self.panes.code.dir)
    }

    /// A view holds the tab: every tab but the chat.
    pub(super) fn side_view(&self) -> bool {
        self.panes.pane != Pane::Chat
    }

    /// The code tab without the chat beside its editor: 0 prompt on the screen.
    pub(super) fn code_alone(&self) -> bool {
        self.panes.pane == Pane::Code && self.panes.code.side.layout.chat.is_empty()
    }

    /// The code tab with the keys in its editor or a terminal: nothing is written into the prompt.
    pub(super) fn chat_idle(&self) -> bool {
        self.panes.pane == Pane::Code && !self.panes.prompt_focus
    }

    /// The code tab's editor has the keys.
    pub(super) fn editor_keys(&self) -> bool {
        self.panes.pane == Pane::Code && self.code_shown() && self.region() == Region::View
    }

    /// A panel, menu or dropdown over the view: its keys come first.
    pub(super) fn overlay_open(&self) -> bool {
        self.access_panel.is_some()
            || self.notes_panel.is_some()
            || self.menu.is_some()
            || self.threads_overlay.is_open()
            || self.ctx.is_some()
            || self.ide.ide_pick.is_some()
    }

    /// The editor gets every key but codehead's (`host_key`). 0 editor: the hidden prompt still gets 0 text.
    pub(super) fn key_editor(&mut self, key: KeyEvent) -> Option<bool> {
        if !self.chat_idle() || self.overlay_open() {
            return None;
        }

        if code::host_key(&key, Pane::ALL.len()) {
            return None;
        }

        let goes_on = matches!(key.code, KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab)
            || key == KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        if !self.code_shown() && goes_on {
            return None;
        }

        code::with(&self.panes.code.dir, |session| session.key(key));

        if key == KeyEvent::from(KeyCode::Esc) {
            return Some(self.escaped_twice());
        }

        // `esc o esc`, typed fast, is the editor's
        self.keys.last_esc = None;

        Some(false)
    }

    /// The code tab, the keys in its editor (started if none runs); also the yes to the question on the repo's config.
    pub(super) fn open_code(&mut self) {
        if self.panes.pane == Pane::Code
            && !self.code_shown()
            && let Some(blocked) = self.panes.code.blocked.take()
        {
            match blocked.allow() {
                Ok(()) => self.start_editor(blocked.editor),
                Err(error) => self.toast(format!("code tab: {error}")),
            }

            return;
        }

        self.set_pane(Pane::Code);
        self.auto_code();
        self.set_region(Region::View);

        if self.code_shown() {
            return;
        }

        if self.panes.code.auto {
            self.toast("the thread's worktree is being made · the editor starts there");
        } else {
            self.start_code(None);
        }
    }

    /// The code tab's editor at TARGET (file, line; None: on the checkout), started at the next draw.
    pub(super) fn start_code(&mut self, target: Option<(&Path, u32)>) {
        let Some(editor) = (self.panes.code.resolve)(&self.panes.code.dir, target) else {
            self.toast(code::no_editor());
            return;
        };

        self.start_editor(editor);
    }

    /// Starts the editor of a code tab without one, on the worktree (once the host made it), at the first change.
    pub(super) fn auto_code(&mut self) {
        let shown = self.code_shown() && !self.panes.code.waiting;
        if self.panes.pane != Pane::Code || !self.panes.code.auto || shown {
            return;
        }

        let thread = crate::engine::store::load(&self.id);

        self.panes.code.waiting = worktree_pending(thread.as_ref());

        if self.panes.code.waiting {
            return;
        }

        if let Some(dir) = thread
            .as_ref()
            .map(crate::engine::store::Thread::work_dir)
            .filter(|dir| dir.is_dir())
        {
            self.panes.code.dir = super::workspot::top(&dir);
        }

        let base = thread.and_then(|thread| thread.base_commit);

        self.panes.code.auto = false;

        if self.code_shown() {
            return;
        }

        self.panes.code.pending = self.first_editor(base.as_deref().unwrap_or("HEAD"));
    }

    /// The editor the code tab starts with, at the first file changed since BASE.
    fn first_editor(&self, base: &str) -> Option<code::Editor> {
        let (dir, resolve) = (&self.panes.code.dir, self.panes.code.resolve);

        match super::code_target::first_change(dir, base) {
            Some((file, line)) => resolve(dir, Some((&dir.join(file), line))),
            None => resolve(dir, None),
        }
    }

    /// TARGET (file, line; None: as it is) in the code tab's editor. False: 0 editor set or installed (the IDE's).
    pub(super) fn open_in_code_tab(&mut self, target: Option<(&Path, u32)>) -> bool {
        match target {
            Some((file, line)) if code::live(&self.panes.code.dir) => return self.open_in_editor(file, line),
            None if self.code_shown() => {
                self.open_code();
                return true;
            }
            _ => {}
        }

        let Some(editor) = (self.panes.code.resolve)(&self.panes.code.dir, target) else {
            return false;
        };

        self.start_editor(editor);

        true
    }

    /// EDITOR in the code tab, started at the next draw; the keys in it.
    pub(super) fn start_editor(&mut self, editor: code::Editor) {
        self.panes.code.auto = false;
        self.panes.code.waiting = false;
        self.panes.code.pending = Some(editor);
        self.set_pane(Pane::Code);
        self.set_region(Region::View);
    }

    /// The chat in CHAT if it shows, the editor and the terminals in their places.
    pub(super) fn draw_code_pane(&mut self, frame: &mut Frame, chat: Rect) {
        if self.code_alone() {
            self.layout.stream_rect = Rect::default();
        } else {
            self.draw_stream(frame, chat);
        }

        let area = self.panes.code.side.layout.editor;

        self.layout.view_rect = area;

        // a full-screen pane covers it: it keeps its size
        if !area.is_empty() {
            self.draw_editor(frame, area);
        }

        self.draw_terminals(frame);
    }

    /// The editor in AREA; 0 editor: what starts it.
    fn draw_editor(&mut self, frame: &mut Frame, area: Rect) {
        if !self.code_shown() {
            self.draw_no_editor(frame, area);
            return;
        }

        let dir = self.panes.code.dir.clone();

        if let Some(editor) = self.panes.code.pending.take()
            && !self.start_pending(&dir, editor, area)
        {
            self.draw_no_editor(frame, area);
            return;
        }

        let focused = self.editor_keys();

        let cursor = code::with(&dir, |session| {
            session.focus(focused);
            session.draw(frame.buffer_mut(), area)
        });

        let Some(cursor) = cursor else {
            // a restart: the old editor ends, the new one is not up yet
            frame
                .buffer_mut()
                .set_string(area.x + 1, area.y, "the editor starts…", crate::ui::theme::muted());
            return;
        };

        // a menu over the editor keeps the terminal's cursor
        if let Some(cursor) = cursor.filter(|_| focused && !self.code_covered()) {
            frame.set_cursor_position(cursor);
            self.panes.code.shape = code::with(&dir, |session| session.cursor_shape());
        }
    }

    fn draw_no_editor(&self, frame: &mut Frame, area: Rect) {
        let text = if let Some(blocked) = &self.panes.code.blocked {
            blocked.line("alt+1")
        } else if self.panes.code.auto {
            "the thread's worktree is being made · its editor starts there".to_string()
        } else {
            "0 editor runs · alt+1 / F1: start it · settings: code_editor".to_string()
        };

        let lines = Paragraph::new(text)
            .style(crate::ui::theme::muted())
            .wrap(Wrap { trim: true });

        frame.render_widget(lines, area.inner(Margin::new(1, 0)));
    }

    /// Starts EDITOR on DIR in AREA. False: it failed (a toast says why) or waits for the owner's yes.
    fn start_pending(&mut self, dir: &Path, editor: code::Editor, area: Rect) -> bool {
        let name = editor.name.clone();

        self.panes.code.blocked = None;

        match code::start(dir, editor, area.width, area.height) {
            Ok(()) => {}
            Err(code::Refused::Config(blocked)) => {
                self.panes.code.blocked = Some(blocked);
                return false;
            }
            Err(code::Refused::Failed(error)) => {
                self.toast(format!("code tab: {error}"));
                return false;
            }
        }

        let running = code::count();

        if running > code::max_sessions() {
            self.toast(format!(
                "{running} editors run: touched ones stay up · quit {name} in it to free its memory"
            ));
        }

        true
    }

    /// After a frame: the terminal's cursor takes the editor's shape while it has the keys, else its own.
    pub(super) fn send_cursor_shape(&mut self) {
        let shape = self.panes.code.shape.take().unwrap_or(0);
        if shape == self.panes.code.sent {
            return;
        }

        self.panes.code.sent = shape;
        crate::infra::terminal::cursor_shape(shape);
    }

    /// A drag that began in the editor stays the editor's until the button is up, out of its pane too. True: taken.
    pub(super) fn mouse_editor_drag(&mut self, event: MouseEvent) -> bool {
        if self.panes.pane != Pane::Code {
            return false;
        }

        // a press ends a drag whose button-up got lost (focus out, alt+2 mid-drag): a new click
        let press = matches!(event.kind, MouseEventKind::Down(_));

        let held = code::with(&self.panes.code.dir, |session| {
            session.held &= !press;
            session.held
        })
        .unwrap_or(false);

        if held {
            self.mouse_editor(event);
        }

        held
    }

    pub(super) fn mouse_editor(&mut self, event: MouseEvent) {
        let area = self.layout.view_rect;

        code::with(&self.panes.code.dir, |session| session.mouse(event, area));
    }

    /// TEXT pasted into the terminal or the editor that has the keys; false: neither.
    pub(super) fn paste_code(&mut self, text: &str) -> bool {
        if self.panes.pane != Pane::Code {
            return false;
        }

        self.panes.code.side.menu_open()
            || self
                .panes
                .code
                .with_panes(|panes, place| panes.terminals.paste(text, place))
            || self.paste_editor(text)
    }

    pub(super) fn paste_editor(&self, text: &str) -> bool {
        self.editor_keys() && code::with(&self.panes.code.dir, |session| session.paste(text)).is_some()
    }

    /// Editors that ended leave the code tab; a failed restart says why. True: a change.
    pub(super) fn poll_code(&mut self) -> bool {
        let ended = code::reap();
        let failure = code::take_failure();
        let mine = ended.iter().find(|(dir, _)| *dir == self.panes.code.dir);

        if let Some((_, name)) = mine {
            self.toast(format!("{name} ended · alt+1: start it again"));
        }

        if let Some(error) = &failure {
            self.toast(format!("code tab: {error}"));
        }

        crate::domain::terminals::reap() || !ended.is_empty() || failure.is_some()
    }

    /// FILE at LINE into the code tab's editor. False: 0 editor runs there (the IDE opens it).
    pub(super) fn open_in_editor(&mut self, file: &Path, line: u32) -> bool {
        let dir = self.panes.code.dir.clone();

        let path = if file.is_absolute() {
            file.to_path_buf()
        } else {
            dir.join(file)
        };

        let shown = format!("{}:{line}", path.strip_prefix(&dir).unwrap_or(&path).display());
        let Some((editor, touched, opens)) = code::with(&dir, |session| {
            let opens = code::remote_open(session, &path, line, &shown);

            (session.editor.clone(), session.touched, opens)
        }) else {
            return false;
        };

        if opens {
        } else if editor.open == code::Open::Restart && !touched {
            self.restart_code(&path, line);
        } else {
            self.toast(format!(
                "{} can't take a file from here · open {shown} in it · {}",
                editor.name,
                code::no_remote(&editor)
            ));
        }

        self.set_pane(Pane::Code);
        self.set_region(Region::View);

        true
    }

    /// The untouched editor ends; a new one starts on PATH at LINE.
    fn restart_code(&mut self, path: &Path, line: u32) {
        let Some(editor) = (self.panes.code.resolve)(&self.panes.code.dir, Some((path, line))) else {
            self.toast(code::no_editor());
            return;
        };

        self.restart_editor(editor);
    }

    /// The untouched editor ends; EDITOR starts in its place.
    pub(super) fn restart_editor(&mut self, editor: code::Editor) {
        let area = self.layout.view_rect;

        code::restart(&self.panes.code.dir, editor, area.width.max(20), area.height.max(5));
    }
}
