//! Opens a file in a running Helix: it has 0 remote, so codehead types `:open` once Helix shows its prompt.

use std::path::Path;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::keyboard::{self, Keyboard};
use super::remote::WAIT;

impl Keyboard {
    /// FILE at LINE in the Helix of this keyboard; Err: why it was not typed.
    pub(super) fn open(&self, file: &Path, line: u32) -> Result<(), String> {
        let commands = commands(file, line)?;

        // a Helix that just started: its keys count once its screen is up
        self.wait(WAIT, keyboard::started).ok_or("it did not start in 3 s")?;

        commands.iter().try_for_each(|command| self.run(command))
    }

    /// COMMAND in Helix's prompt. esc twice: out of a picker, then out of insert mode.
    fn run(&self, command: &str) -> Result<(), String> {
        let mode = *self.term.lock().mode();
        let keys = [KeyCode::Esc, KeyCode::Esc, KeyCode::Char(':')].map(|code| KeyEvent::new(code, KeyModifiers::NONE));

        // 1 write: a Helix that just started reads an esc apart from the next key as alt with that key
        self.write(
            keys.into_iter()
                .filter_map(|key| crate::infra::pty::key_bytes(key, mode))
                .flatten()
                .collect(),
        );

        self.fill_prompt(command)
    }

    /// COMMAND into Helix's prompt once it shows; once a command ran, an empty prompt shows that one as a hint.
    pub(super) fn fill_prompt(&self, command: &str) -> Result<(), String> {
        self.wait(WAIT, |term| keyboard::bottom_row(term).starts_with(':').then_some(()))
            .ok_or("0 prompt in 3 s (`:` bound to another command?)")?;
        self.write(format!("\x1b[200~{command}\x1b[201~\r").into_bytes());

        Ok(())
    }
}

/// Security: quotes FILE's path for a Helix command, so a name with `%sh{…}` or a control character never runs.
pub(super) fn quoted(file: &Path) -> Result<String, String> {
    let path = file.display().to_string();
    if path.contains(char::is_control) {
        return Err("a control character in the file's name".into());
    }

    Ok(path.replace('\'', "''"))
}

/// The commands that show FILE as on disk: its old buffer closes first (0 `!`: one with unsaved edits stays).
fn commands(file: &Path, line: u32) -> Result<[String; 2], String> {
    let path = quoted(file)?;

    Ok([
        format!("buffer-close '{path}'"),
        format!("open '{path}:{}'", line.max(1)),
    ])
}

#[cfg(test)]
#[path = "code_typed_tests.rs"]
mod tests;
