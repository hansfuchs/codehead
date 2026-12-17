//! A file into a running Helix: it has 0 remote, so codehead types `:open` as the owner would,
//! once Helix shows its prompt (0 blind keys: a text in insert mode stays as it is).

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use alacritty_terminal::Term;
use alacritty_terminal::event_loop::{EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::Column;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::TermMode;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::remote::WAIT;
use super::session::Listener;

/// 1 file at a time: 2 quick opens would type into each other's prompt.
static TYPING: Mutex<()> = Mutex::new(());

/// A session's screen and keys, usable off the UI thread.
pub(super) struct Keyboard {
    pub(super) term: Arc<FairMutex<Term<Listener>>>,
    pub(super) sender: EventLoopSender,
}

impl Keyboard {
    /// FILE at LINE in the Helix of this keyboard; Err: why it was not typed.
    pub(super) fn open(&self, file: &Path, line: u32) -> Result<(), String> {
        let commands = commands(file, line)?;
        let _typing = TYPING.lock().unwrap_or_else(PoisonError::into_inner);

        // a Helix that just started: its keys count once its screen is up
        wait(&self.term, |term| term.mode().contains(TermMode::ALT_SCREEN)).ok_or("it did not start in 3 s")?;

        commands.iter().try_for_each(|command| self.run(command))
    }

    /// COMMAND in Helix's prompt. esc twice: out of a picker, then out of insert mode.
    fn run(&self, command: &str) -> Result<(), String> {
        for code in [KeyCode::Esc, KeyCode::Esc, KeyCode::Char(':')] {
            let mode = *self.term.lock().mode();
            let key = KeyEvent::new(code, KeyModifiers::NONE);

            self.write(super::key_bytes::key_bytes(key, mode).unwrap_or_default());
        }

        wait(&self.term, prompt_shows).ok_or("0 prompt in 3 s (`:` bound to another command?)")?;
        self.write(format!("\x1b[200~{command}\x1b[201~\r").into_bytes());

        Ok(())
    }

    fn write(&self, bytes: Vec<u8>) {
        let _ = self.sender.send(Msg::Input(bytes.into()));
    }
}

/// Until the screen of TERM is READY; None: it was not in `WAIT`.
fn wait(term: &FairMutex<Term<Listener>>, ready: fn(&Term<Listener>) -> bool) -> Option<()> {
    let started = Instant::now();

    while !ready(&term.lock()) {
        if started.elapsed() > WAIT {
            return None;
        }

        std::thread::sleep(Duration::from_millis(5));
    }

    Some(())
}

/// Helix's prompt: `:` leads the bottom row, where 0 buffer text ever is. Once a command ran, the
/// empty prompt shows that one behind it, as a hint.
fn prompt_shows(term: &Term<Listener>) -> bool {
    term.grid()[term.bottommost_line()][Column(0)].c == ':'
}

/// The commands that show FILE at LINE as it is on disk: an open buffer keeps the text it read
/// before an agent's edit, so it closes first (0 `!`: one with unsaved edits stays).
/// Security: Helix runs `%sh{…}` in a command unless it is in single quotes, and a control
/// character would end the line: a file's name must never become a command.
fn commands(file: &Path, line: u32) -> Result<[String; 2], String> {
    let path = file.display().to_string();
    if path.contains(char::is_control) {
        return Err("a control character in the file's name".into());
    }

    let path = path.replace('\'', "''");

    Ok([
        format!("buffer-close '{path}'"),
        format!("open '{path}:{}'", line.max(1)),
    ])
}

#[cfg(test)]
#[path = "code_typed_tests.rs"]
mod tests;
