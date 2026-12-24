//! 1 program in a pseudo terminal: alacritty's PTY, grid and reader thread, for the editor and the shells.

mod key_bytes;
mod mouse_bytes;
mod running;
mod tap;

use std::fs::File;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use alacritty_terminal::Term;
use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, TermMode};
use alacritty_terminal::tty;
use alacritty_terminal::vte::ansi::{CursorShape, CursorStyle, Rgb};

pub(crate) use key_bytes::key_bytes;
pub(crate) use mouse_bytes::mouse_bytes;
pub(crate) use running::account_shell;
pub(crate) use tap::{Exits, INTERRUPTED};

/// The env hidden from the program: it would think it runs in codehead's terminal, or in a multiplexer.
const HIDDEN_ENV: [&str; 7] = [
    "TMUX",
    "TMUX_PANE",
    "KITTY_WINDOW_ID",
    "TERM_PROGRAM",
    "WEZTERM_PANE",
    "ALACRITTY_WINDOW_ID",
    "WINDOWID",
];

/// How long a program has to end by itself.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// A listener's exit code before the program ended.
const RUNS: i32 = i32::MIN;

/// The reader thread's news for the UI: the grid changed, the child ended.
#[derive(Clone)]
pub(crate) struct Listener {
    sender: Arc<OnceLock<EventLoopSender>>,
    size: Arc<FairMutex<(u16, u16)>>,
    exited: Arc<AtomicBool>,
    code: Arc<AtomicI32>,
    /// 0 pane shows it: its output wakes 0 frame.
    hidden: Arc<AtomicBool>,
}

impl EventListener for Listener {
    fn send_event(&self, event: Event) {
        match event {
            Event::Wakeup | Event::Title(_) | Event::ResetTitle if self.hidden.load(Ordering::Relaxed) => {}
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
            Event::ChildExit(status) => {
                self.code.store(status.code().unwrap_or(-1), Ordering::Relaxed);
                self.exited.store(true, Ordering::Relaxed);
                crate::infra::bus::changed();
            }
            Event::Exit => {
                self.exited.store(true, Ordering::Relaxed);
                crate::infra::bus::changed();
            }
            _ => {}
        }
    }
}

impl Listener {
    fn new(columns: u16, lines: u16) -> Self {
        Self {
            sender: Arc::default(),
            size: Arc::new(FairMutex::new((columns, lines))),
            exited: Arc::default(),
            code: Arc::new(AtomicI32::new(RUNS)),
            hidden: Arc::default(),
        }
    }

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
    let palette = crate::domain::palette::pal();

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
        // the colors the program's default cells are drawn in: the terminal's own (Color::Reset)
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

/// ARGV under `env`, which unsets the hidden vars: alacritty can only set them, and "" would still count as set.
fn env_argv(argv: &[String]) -> Vec<String> {
    let hidden = HIDDEN_ENV.iter().map(|key| (*key).to_string()).chain(
        std::env::vars_os()
            .filter_map(|(key, _)| key.into_string().ok())
            .filter(|key| key.starts_with("CODEHEAD_")),
    );

    hidden
        .flat_map(|key| ["-u".to_string(), key])
        .chain(std::iter::once("--".to_string()))
        .chain(argv.iter().cloned())
        .collect()
}

fn grid_config(scrollback: usize) -> Config {
    Config {
        kitty_keyboard: true,
        scrolling_history: scrollback,
        // hollow: never asked for by a program (DECSCUSR has 0 such shape), so "0 ask yet"
        default_cursor_style: CursorStyle {
            shape: CursorShape::HollowBlock,
            blinking: false,
        },
        ..Config::default()
    }
}

/// What runs in a PTY.
pub(crate) struct Program {
    pub dir: PathBuf,
    pub argv: Vec<String>,
    /// Set on top of codehead's own env.
    pub env: Vec<(String, String)>,
    /// Lines kept above the screen.
    pub scrollback: usize,
}

pub(crate) struct Pty {
    pub term: Arc<FairMutex<Term<Listener>>>,
    pub sender: EventLoopSender,
    listener: Listener,
    reader: Option<JoinHandle<()>>,
    /// The program's process (`env` becomes it), the leader of its group.
    pub pid: u32,
    /// The PTY's own end: it knows which group of processes has the terminal.
    master: File,
    pub exits: Arc<Exits>,
}

impl Pty {
    /// PROGRAM in a COLUMNS x LINES terminal.
    pub(crate) fn start(program: &Program, columns: u16, lines: u16) -> Result<Self, String> {
        let (columns, lines) = (columns.max(2), lines.max(2));
        let env = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")]
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .chain(program.env.iter().cloned())
            .collect();
        let name = program.argv.first().ok_or("an empty command")?;
        let options = tty::Options {
            shell: Some(tty::Shell::new("env".into(), env_argv(&program.argv))),
            working_directory: Some(program.dir.clone()),
            drain_on_exit: false,
            env,
        };
        let named = |error: std::io::Error| format!("{name}: {error}");
        let pty = tty::new(&options, window_size(columns, lines), 0).map_err(named)?;
        let pid = pty.child().id();
        let master = pty.file().try_clone().map_err(named)?;
        let listener = Listener::new(columns, lines);
        let exits = Arc::new(Exits::default());
        let tapped = tap::Tapped::new(pty, exits.clone()).map_err(named)?;
        let term = Arc::new(FairMutex::new(Term::new(
            grid_config(program.scrollback),
            &Size(columns, lines),
            listener.clone(),
        )));

        // drains: the last words of a program that ends at once are why it did
        let event_loop = EventLoop::new(term.clone(), listener.clone(), tapped, true, false).map_err(named)?;
        let sender = event_loop.channel();

        let _ = listener.sender.set(event_loop.channel());
        let handle = event_loop.spawn();

        // the loop hands its PTY back as it ends: dropped here, the child gets its SIGHUP + reaped
        let reader = std::thread::spawn(move || drop(handle.join()));

        Ok(Self {
            term,
            sender,
            listener,
            reader: Some(reader),
            pid,
            master,
            exits,
        })
    }

    /// The program ended (or its PTY broke).
    pub(crate) fn exited(&self) -> bool {
        self.listener.exited.load(Ordering::Relaxed)
    }

    /// The ended program's exit code; -1: a signal ended it.
    pub(crate) fn exit_code(&self) -> Option<i32> {
        let code = self.listener.code.load(Ordering::Relaxed);

        (code != RUNS).then_some(code)
    }

    /// HIDDEN: its output wakes 0 frame.
    pub(crate) fn hide(&self, hidden: bool) {
        self.listener.hidden.store(hidden, Ordering::Relaxed);
    }

    pub(crate) fn mode(&self) -> TermMode {
        *self.term.lock().mode()
    }

    pub(crate) fn write(&self, bytes: Vec<u8>) {
        // 0 bytes would block every later one: the event loop waits for them to be taken
        if !bytes.is_empty() {
            let _ = self.sender.send(Msg::Input(bytes.into()));
        }
    }

    /// TEXT as a paste: wrapped in bracketed paste marks once the program asks for them.
    pub(crate) fn paste_bytes(&self, text: &str) -> Vec<u8> {
        // a paste that holds the end mark would end the paste early: the mark goes
        let text = text.replace("\x1b[201~", "");

        if self.mode().contains(TermMode::BRACKETED_PASTE) {
            format!("\x1b[200~{text}\x1b[201~").into_bytes()
        } else {
            text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
        }
    }

    pub(crate) fn size(&self) -> (u16, u16) {
        *self.listener.size.lock()
    }

    /// The program draws COLUMNS x LINES from now on; false: it does already.
    pub(crate) fn resize(&self, columns: u16, lines: u16) -> bool {
        let (columns, lines) = (columns.max(2), lines.max(2));

        let mut size = self.listener.size.lock();
        if *size == (columns, lines) {
            return false;
        }

        *size = (columns, lines);
        drop(size);

        self.term.lock().resize(Size(columns, lines));
        let _ = self.sender.send(Msg::Resize(window_size(columns, lines)));

        true
    }

    /// The DECSCUSR number of the cursor the program asked for; 0: it asked for none, the terminal's own.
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

    /// The command that runs in the shell; None: the shell itself waits for one.
    pub(crate) fn command(&self) -> Option<String> {
        let front = running::front(&self.master).filter(|front| *front != self.pid && !self.exited())?;

        // a pipe's first program can be gone while the rest runs
        Some(running::name(front).unwrap_or_else(|| "a command".into()))
    }

    /// The program gets SIGHUP; WAIT: back once it was reaped, 2 s at most, as a program can ignore SIGHUP.
    pub(crate) fn stop(self, wait: bool) {
        self.hang_up(wait);
    }

    /// SIGHUP to the shell and what runs in it, 2 s, then SIGKILL. Back once that is done.
    pub(crate) fn end(self) {
        let (pid, front) = (self.pid, running::front(&self.master));

        if self.hang_up(true) {
            return;
        }

        if let Some(front) = front {
            running::kill_front(front, pid);
        }

        crate::infra::process::kill_group(pid);
    }

    /// True once the program was reaped (0 WAIT: false), 2 s at most.
    fn hang_up(self, wait: bool) -> bool {
        let Self {
            sender, reader, master, ..
        } = self;

        // the last open end of the PTY tells every program on it
        drop(master);
        let _ = sender.send(Msg::Shutdown);

        let Some(reader) = reader.filter(|_| wait) else {
            return false;
        };

        let started = std::time::Instant::now();

        while !reader.is_finished() && started.elapsed() < STOP_WAIT {
            std::thread::sleep(Duration::from_millis(10));
        }

        reader.is_finished()
    }
}
