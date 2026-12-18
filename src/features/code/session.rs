//! 1 editor in a pseudo terminal: alacritty's PTY, its reader thread (the VT parser writes the
//! grid), the bytes codehead's keys, mouse and pastes become.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Rgb};
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::{KeyEvent, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::editors::Editor;

/// The env a hosted editor must not see: it would think it runs in codehead's terminal, or in a
/// multiplexer it can talk to.
const HIDDEN_ENV: [&str; 7] = [
    "TMUX",
    "TMUX_PANE",
    "KITTY_WINDOW_ID",
    "TERM_PROGRAM",
    "WEZTERM_PANE",
    "ALACRITTY_WINDOW_ID",
    "WINDOWID",
];

const STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// The reader thread's news for the UI: the grid changed, the child ended.
#[derive(Clone)]
pub(crate) struct Listener {
    sender: Arc<std::sync::OnceLock<EventLoopSender>>,
    size: Arc<FairMutex<(u16, u16)>>,
    exited: Arc<AtomicBool>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup | Event::Title(_) | Event::ResetTitle => crate::infra::bus::changed(),
            // DA, DSR, kitty keyboard queries: the terminal answers the program
            Event::PtyWrite(text) => self.write(text.into_bytes()),
            Event::ColorRequest(index, format) => self.write(format(palette_rgb(index)).into_bytes()),
            Event::TextAreaSizeRequest(format) => {
                let (columns, lines) = *self.size.lock();

                self.write(format(window_size(columns, lines)).into_bytes());
            }
            Event::ClipboardStore(_, text) => {
                crate::infra::clip::copy(&text);
            }
            Event::ChildExit(_) | Event::Exit => {
                self.exited.store(true, Ordering::Relaxed);
                crate::infra::bus::changed();
            }
            _ => {}
        }
    }
}

impl Listener {
    fn write(&self, bytes: Vec<u8>) {
        if let Some(sender) = self.sender.get() {
            let _ = sender.send(Msg::Input(bytes.into()));
        }
    }
}

/// Palette entry INDEX (0-15, 256 fg, 257 bg) as the terminal around codehead shows it.
fn palette_rgb(index: usize) -> Rgb {
    let rgb = |color| match color {
        ratatui::style::Color::Rgb(red, green, blue) => Rgb {
            r: red,
            g: green,
            b: blue,
        },
        _ => Rgb {
            r: 0x80,
            g: 0x80,
            b: 0x80,
        },
    };
    let palette = crate::ui::theme::pal();

    let terminal = |at: usize| {
        crate::domain::palette::DEFAULT_COLORS
            .get()
            .and_then(|colors| colors[at])
            .map(|(red, green, blue)| Rgb {
                r: red,
                g: green,
                b: blue,
            })
    };

    match index {
        0..16 => {
            let (red, green, blue) = crate::domain::palette::PALETTE
                .get()
                .map_or((0x80, 0x80, 0x80), |colors| colors[index]);

            Rgb {
                r: red,
                g: green,
                b: blue,
            }
        }
        // the colors the editor's default cells are drawn in: the terminal's own (Color::Reset)
        256 => terminal(0).unwrap_or_else(|| rgb(palette.text)),
        257 => terminal(1).unwrap_or_else(|| rgb(palette.base)),
        _ => rgb(palette.text),
    }
}

fn window_size(columns: u16, lines: u16) -> WindowSize {
    WindowSize {
        num_lines: lines,
        num_cols: columns,
        cell_width: 1,
        cell_height: 1,
    }
}

struct Size(u16, u16);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        usize::from(self.1)
    }

    fn screen_lines(&self) -> usize {
        usize::from(self.1)
    }

    fn columns(&self) -> usize {
        usize::from(self.0)
    }
}

pub(crate) struct Session {
    pub dir: PathBuf,
    pub editor: Editor,
    term: Arc<FairMutex<Term<Listener>>>,
    sender: EventLoopSender,
    listener: Listener,
    reader: Option<JoinHandle<()>>,
    /// The editor's process (`env` becomes it), the leader of its group.
    pid: u32,
    /// The theme codehead gave it; None: its own colors.
    pub(super) worn: Option<super::helix_theme::Worn>,
    /// A key, a click or a paste went in: the owner's state lives in it (never restarted).
    pub touched: bool,
    /// A button went down in the editor and is not up yet: its drag follows the mouse out.
    pub held: bool,
    /// Files agents changed up to then (unix ms) are in it, or the owner was told to reload.
    pub synced: u64,
    /// The focus the program heard last (focus in / out reports).
    focused: bool,
}

/// `env`'s ARGV: the hidden vars unset (alacritty's env only sets: "" would still count as
/// set), then the editor's ARGV.
fn env_argv(argv: &[String]) -> Vec<String> {
    let hidden = HIDDEN_ENV.iter().map(|key| (*key).to_string()).chain(
        std::env::vars()
            .map(|(key, _)| key)
            .filter(|key| key.starts_with("CODEHEAD_")),
    );

    hidden
        .flat_map(|key| ["-u".to_string(), key])
        .chain(std::iter::once("--".to_string()))
        .chain(argv.iter().cloned())
        .collect()
}

impl Session {
    /// EDITOR on checkout DIR in a COLUMNS x LINES terminal.
    pub(crate) fn start(dir: &Path, editor: Editor, columns: u16, lines: u16) -> Result<Self, String> {
        let (columns, lines) = (columns.max(2), lines.max(2));
        let env = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        let program = editor.argv.first().ok_or("an empty command")?.clone();
        let options = tty::Options {
            shell: Some(tty::Shell::new("env".into(), env_argv(&editor.argv))),
            working_directory: Some(dir.to_path_buf()),
            drain_on_exit: false,
            env,
        };
        let pty = tty::new(&options, window_size(columns, lines), 0).map_err(|error| format!("{program}: {error}"))?;
        let pid = pty.child().id();
        let listener = Listener {
            sender: Arc::default(),
            size: Arc::new(FairMutex::new((columns, lines))),
            exited: Arc::default(),
        };
        let config = Config {
            kitty_keyboard: true,
            // hollow: never asked for by a program (DECSCUSR has 0 such shape), so "0 ask yet"
            default_cursor_style: CursorStyle {
                shape: CursorShape::HollowBlock,
                blinking: false,
            },
            ..Config::default()
        };
        let term = Arc::new(FairMutex::new(Term::new(
            config,
            &Size(columns, lines),
            listener.clone(),
        )));
        let event_loop = EventLoop::new(term.clone(), listener.clone(), pty, false, false)
            .map_err(|error| format!("{program}: {error}"))?;
        let sender = event_loop.channel();

        let _ = listener.sender.set(event_loop.channel());
        let handle = event_loop.spawn();

        // the loop hands its PTY back as it ends: dropped here, the child gets its SIGHUP + reaped
        let reader = std::thread::spawn(move || drop(handle.join()));

        Ok(Self {
            dir: dir.to_path_buf(),
            editor,
            term,
            sender,
            listener,
            reader: Some(reader),
            pid,
            worn: None,
            touched: false,
            held: false,
            synced: crate::engine::now_ms(),
            focused: false,
        })
    }

    /// The program ended (or its PTY broke).
    pub(crate) fn exited(&self) -> bool {
        self.listener.exited.load(Ordering::Relaxed)
    }

    /// An editor that stopped itself (ctrl+z: suspend) goes on: 0 shell here to bring it back.
    pub(super) fn unstop(&self) {
        crate::infra::spawn::continue_stopped(self.pid);
    }

    /// Helix in the palette in use: codehead's scheme changed while it ran. Only once it has the
    /// alternate screen: before that the signal would end it.
    pub(super) fn recolor(&mut self) {
        let palette = crate::domain::palette::pal();
        let same = self.worn.as_ref().is_none_or(|worn| worn.palette == palette);
        if same || !self.mode().contains(TermMode::ALT_SCREEN) {
            return;
        }

        let Some(worn) = &mut self.worn else { return };

        worn.palette = palette;

        if worn.write() {
            crate::infra::spawn::reload(self.pid);
        }
    }

    pub(super) fn keyboard(&self) -> super::typed::Keyboard {
        super::typed::Keyboard {
            term: self.term.clone(),
            sender: self.sender.clone(),
        }
    }

    fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    fn write(&self, bytes: Vec<u8>) {
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }

    /// KEY to the program; false: 0 bytes for it.
    pub(crate) fn key(&mut self, key: KeyEvent) -> bool {
        let Some(bytes) = super::key_bytes::key_bytes(key, self.mode()) else {
            return false;
        };

        self.touched = true;
        self.write(bytes);
        true
    }

    /// EVENT over AREA (where the editor was drawn) to the program.
    /// Hover and the wheel leave it untouched: they change 0 state worth keeping.
    pub(crate) fn mouse(&mut self, event: MouseEvent, area: Rect) {
        let inside = area.contains(Position::new(event.column, event.row));
        let follow = self.held && matches!(event.kind, MouseEventKind::Drag(_) | MouseEventKind::Up(_));
        if !inside && !follow {
            return;
        }

        match event.kind {
            MouseEventKind::Down(_) => (self.held, self.touched) = (true, true),
            MouseEventKind::Up(_) => self.held = false,
            _ => {}
        }

        // a drag past the edge stays on it, as in a terminal
        let column = event.column.saturating_sub(area.x).min(area.width.saturating_sub(1));
        let row = event.row.saturating_sub(area.y).min(area.height.saturating_sub(1));

        if let Some(bytes) = super::mouse_bytes::mouse_bytes(event, column, row, self.mode()) {
            self.write(bytes);
        }
    }

    /// TEXT pasted: wrapped in bracketed paste marks once the program asks for them.
    pub(crate) fn paste(&mut self, text: &str) {
        let bracketed = self.mode().contains(TermMode::BRACKETED_PASTE);

        // a paste that holds the end mark would end the paste early: the mark goes
        let text = text.replace("\x1b[201~", "");

        let bytes = if bracketed {
            format!("\x1b[200~{text}\x1b[201~")
        } else {
            text.replace("\r\n", "\r").replace('\n', "\r")
        };

        self.touched = true;
        self.write(bytes.into_bytes());
    }

    /// The program draws COLUMNS x LINES from now on (a no-op at that size already).
    pub(crate) fn resize(&self, columns: u16, lines: u16) {
        let (columns, lines) = (columns.max(2), lines.max(2));

        let mut size = self.listener.size.lock();
        if *size == (columns, lines) {
            return;
        }

        *size = (columns, lines);
        drop(size);

        self.term.lock().resize(Size(columns, lines));
        let _ = self.sender.send(Msg::Resize(window_size(columns, lines)));
    }

    /// FOCUSED as the program hears it: `CSI I` / `CSI O` once it asks for focus reports.
    /// 0 focus while the terminal's window has none.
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
    pub(crate) fn draw(&self, buf: &mut Buffer, area: Rect) -> Option<Position> {
        self.resize(area.width, area.height);

        let term = self.term.lock();

        super::grid_draw::draw_grid(&term, buf, area)
    }

    /// The DECSCUSR number of the cursor the program asked for (a beam in Neovim's insert mode);
    /// 0: it asked for none, the terminal's own.
    pub(crate) fn cursor_shape(&self) -> u8 {
        let style = self.term.lock().cursor_style();
        let steady = u8::from(!style.blinking);

        match style.shape {
            CursorShape::Block => 1 + steady,
            CursorShape::Underline => 3 + steady,
            CursorShape::Beam => 5 + steady,
            CursorShape::HollowBlock | CursorShape::Hidden => 0,
        }
    }

    /// The program gets SIGHUP; WAIT: back once it was reaped (2 s at most: one that ignores
    /// SIGHUP keeps its reader thread, never the caller).
    pub(crate) fn stop(mut self, wait: bool) {
        let _ = self.sender.send(Msg::Shutdown);

        let Some(reader) = self.reader.take().filter(|_| wait) else {
            return;
        };

        let started = std::time::Instant::now();

        while !reader.is_finished() && started.elapsed() < STOP_WAIT {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}

#[cfg(test)]
#[path = "code_session_tests.rs"]
mod tests;
