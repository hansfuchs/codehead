//! 1 editor in a pseudo terminal, and the bytes the owner's input becomes.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use alacritty_terminal::term::TermMode;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::claims::locks;
use super::editors::Editor;
use super::guard::Input;
use super::keyboard::{Job, Keyboard};
use super::overlay::Question;
use super::row::Live;
use super::turns::Why;
use super::watch::Left;
use crate::infra::pty::{Program, Pty};

/// Work with a Neovim over its socket.
type Aside = Box<dyn FnOnce(&Path) + Send>;

pub(crate) struct Session {
    pub dir: PathBuf,
    pub editor: Editor,
    pty: Pty,
    pub(super) keyboard: Keyboard,
    jobs: std::sync::mpsc::Sender<Job>,
    /// Questions to a Neovim, 1 after the other, beside its keys.
    aside: Option<std::sync::mpsc::Sender<Aside>>,
    pub(super) told: Arc<std::sync::Mutex<super::claims::Told>>,
    /// codehead's config in it: the theme, the keys codehead asks it with. None: its own.
    pub(super) worn: Option<super::helix_theme::Worn>,
    /// A key, a click or a paste went in: the owner's state lives in it (never restarted).
    pub touched: bool,
    /// A button went down in the editor and is not up yet: its drag follows the mouse out.
    pub held: bool,
    /// What agents do to its files, drawn over it.
    overlay: super::overlay::Overlay,
    /// The live view over it.
    pub(super) watch: Option<super::watch::Watch>,
    /// The focus the program heard last (focus in / out reports).
    focused: bool,
}

impl Session {
    /// EDITOR on checkout DIR in a COLUMNS x LINES terminal.
    pub(crate) fn start(dir: &Path, editor: Editor, columns: u16, lines: u16) -> Result<Self, String> {
        let program = Program {
            dir: dir.to_path_buf(),
            argv: editor.argv.clone(),
            env: Vec::new(),
            scrollback: 0,
        };
        let pty = Pty::start(&program, columns, lines)?;
        let (keyboard, jobs) = Keyboard::start(pty.term.clone(), pty.sender.clone(), super::claims::real(dir));
        let aside = editor.socket.clone().map(aside);

        Ok(Self {
            dir: dir.to_path_buf(),
            editor,
            pty,
            keyboard,
            jobs,
            aside,
            told: Arc::default(),
            worn: None,
            touched: false,
            held: false,
            overlay: super::overlay::Overlay::default(),
            watch: None,
            focused: false,
        })
    }

    /// The program ended (or its PTY broke).
    pub(crate) fn exited(&self) -> bool {
        self.pty.exited()
    }

    /// An editor that stopped itself (ctrl+z: suspend) goes on: 0 shell here to bring it back.
    pub(super) fn unstop(&self) {
        crate::infra::spawn::continue_stopped(self.pty.pid);
    }

    /// Helix in the changed palette, only once it has the alternate screen: before that the signal would end it.
    pub(super) fn recolor(&mut self) {
        let palette = crate::domain::palette::pal();
        let same = self
            .worn
            .as_ref()
            .and_then(|worn| worn.palette)
            .is_none_or(|worn| worn == palette);
        if same || !self.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }

        let Some(worn) = &mut self.worn else { return };

        worn.palette = Some(palette);

        // a reload reads the repo's own config too: one written since the start is a new question, not a command to run
        if worn.write() && super::repo_config::check(&self.dir, self.editor.clone()).is_ok() {
            crate::infra::spawn::reload(self.pty.pid);
        }
    }

    /// JOB on the writer thread: after every key already pressed, before the next.
    pub(super) fn run(&self, job: impl FnOnce(&Keyboard) + Send + 'static) {
        let _ = self.jobs.send(Job::Run(Box::new(job)));
    }

    /// JOB with a Neovim's socket, off the UI thread, after the ones before it.
    pub(super) fn aside(&self, job: impl FnOnce(&Path) + Send + 'static) {
        if let Some(aside) = &self.aside {
            let _ = aside.send(Box::new(job));
        }
    }

    fn mode(&self) -> TermMode {
        self.pty.mode()
    }

    fn write(&self, bytes: Vec<u8>) {
        let _ = self.jobs.send(Job::Bytes(bytes));
    }

    /// BYTES, the owner's INPUT: a Helix gets it past its guard.
    fn input(&mut self, input: Input, bytes: Vec<u8>) {
        if self.worn.is_none() {
            self.write(bytes);
            return;
        }

        let _ = self.jobs.send(Job::Owner(input, bytes));
    }

    /// BYTES closed the live view: they land only as text.
    fn first(&mut self, bytes: Vec<u8>) {
        let Some(socket) = self.neovim() else {
            self.input(Input::First, bytes);
            return;
        };

        self.run(move |keyboard| super::neovim::type_text(&socket, keyboard, bytes));
    }

    /// The owner typed or clicked.
    fn touch(&mut self) {
        self.touched = true;

        locks().pressed(&self.keyboard.root, Instant::now());
    }

    /// The owner's yes to the agent that asks for a file here: saves unsaved text first. False: 0 agent asks.
    fn grant(&self) -> bool {
        let now = Instant::now();
        let mut locks = locks();
        let Some((who, file, why)) = locks
            .answerable(self.root())
            .map(|(turn, held, ask)| (turn.who.clone(), held.file.clone(), ask.why))
        else {
            return false;
        };

        locks.grant(&who, &file, now);
        drop(locks);

        if why == Why::Unsaved {
            drop(self.save());
        }

        true
    }

    /// KEY to the program; false: 0 bytes for it.
    pub(crate) fn key(&mut self, key: KeyEvent) -> bool {
        let Some(bytes) = crate::infra::pty::key_bytes(key, self.mode()) else {
            return false;
        };

        let yes = key.code == KeyCode::Enter && key.modifiers == KeyModifiers::CONTROL;

        if yes && self.grant() {
            self.touch();
            return true;
        }

        match self.watch_key(&key) {
            Left::Nothing => return true,
            Left::First => {
                self.touch();
                self.first(bytes);
                return true;
            }
            Left::Key => self.touch(),
        }

        if yes && self.neovim().is_some() && locks().guards(self.root()) {
            self.take_back(bytes);
        } else {
            self.input(Input::Key(key), bytes);
        }

        true
    }

    /// EVENT over AREA to the program; hover and the wheel leave it untouched: they change 0 state worth keeping.
    pub(crate) fn mouse(&mut self, event: MouseEvent, area: Rect) {
        let at = Position::new(event.column, event.row);
        let area = self.overlay.editor(area);

        if matches!(event.kind, MouseEventKind::Down(_)) && self.overlay.yes.contains(at) {
            self.grant();
            self.touch();
            return;
        }

        if area.contains(at) && self.watch_mouse(event, area) {
            return;
        }

        let inside = area.contains(at);
        let follow = self.held && matches!(event.kind, MouseEventKind::Drag(_) | MouseEventKind::Up(_));
        if !inside && !follow {
            return;
        }

        match event.kind {
            MouseEventKind::Down(_) => {
                self.held = true;
                self.touch();
            }
            MouseEventKind::Up(_) => self.held = false,
            _ => {}
        }

        // a drag past the edge stays on it, as in a terminal
        let column = event.column.saturating_sub(area.x).min(area.width.saturating_sub(1));
        let row = event.row.saturating_sub(area.y).min(area.height.saturating_sub(1));

        if let Some(bytes) = crate::infra::pty::mouse_bytes(event, column, row, self.mode()) {
            let input = match event.kind {
                MouseEventKind::Down(button) => Input::Press(button),
                _ => Input::Pointer,
            };

            self.input(input, bytes);
        }
    }

    /// TEXT pasted: wrapped in bracketed paste marks once the program asks for them.
    pub(crate) fn paste(&mut self, text: &str) {
        let bytes = self.pty.paste_bytes(text);
        let live = self.live();

        self.watch = None;
        self.touch();

        if live == Live::Shows {
            self.first(bytes);
        } else {
            self.input(Input::Paste, bytes);
        }
    }

    /// The program draws COLUMNS x LINES from now on (a no-op at that size already).
    pub(crate) fn resize(&self, columns: u16, lines: u16) {
        let size = (columns.max(2), lines.max(2));
        if self.pty.size() == size {
            return;
        }

        self.keyboard.resizes(size.into());
        self.pty.resize(columns, lines);
    }

    /// Tells the program FOCUSED once it asks for focus reports; 0 focus while the terminal's window has none.
    pub(crate) fn focus(&mut self, focused: bool) {
        let focused = focused && super::WINDOW_FOCUS.get();
        if self.focused == focused {
            return;
        }

        self.focused = focused;

        if !self.mode().contains(TermMode::FOCUS_IN_OUT) {
            return;
        }

        let report: &[u8] = if focused { b"\x1b[I" } else { b"\x1b[O" };

        self.write(report.to_vec());
    }

    /// The editor into AREA of BUF (resized to it); the cursor's position when it shows.
    pub(crate) fn draw(&mut self, buf: &mut Buffer, area: Rect) -> Option<Position> {
        let now = Instant::now();

        self.follow(self.overlay.editor(area), now);

        let live = self.live();
        let words = super::row::words(&locks(), &self.keyboard.root, live, now);
        let area = self.overlay.row(buf, area, words.as_ref(), live, now);

        self.resize(area.width, area.height);

        let shown = self.watch.as_ref().and_then(super::watch::Watch::visible);

        if let Some(shown) = shown {
            shown.resize(area.width, area.height);
        }

        let keyboard = shown.map_or(&self.keyboard, |shown| &shown.keyboard);
        let cursor = keyboard.draw(buf, area);

        super::helix_theme::paint_command_row(buf, area, self.worn.as_ref());
        let locks = locks();

        self.overlay
            .paint(buf, area, &locks, &self.keyboard.root, keyboard.version());

        let question = Question::of(&locks, &self.keyboard.root, now);

        self.overlay.question(buf, area, cursor, question);

        cursor.filter(|_| shown.is_none())
    }

    /// The DECSCUSR number of the cursor the program asked for; 0: it asked for none, the terminal's own.
    pub(crate) fn cursor_shape(&self) -> u8 {
        self.pty.cursor_shape()
    }

    /// The program gets SIGHUP; WAIT: back once it was reaped, 2 s at most, as a program can ignore SIGHUP.
    pub(crate) fn stop(self, wait: bool) {
        self.pty.stop(wait);
    }
}

fn aside(socket: PathBuf) -> std::sync::mpsc::Sender<Aside> {
    let (sender, queue) = std::sync::mpsc::channel::<Aside>();

    std::thread::spawn(move || queue.into_iter().for_each(|job| job(&socket)));
    sender
}

#[cfg(test)]
#[path = "code_session_tests.rs"]
mod tests;
