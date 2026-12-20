//! A file into a running Helix: it has 0 remote, so codehead types `:open` as the owner would,
//! once Helix shows its prompt (0 blind keys: a text in insert mode stays as it is).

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
        for code in [KeyCode::Esc, KeyCode::Esc, KeyCode::Char(':')] {
            self.press(KeyEvent::new(code, KeyModifiers::NONE));
        }

        self.fill_prompt(command)
    }

    /// COMMAND into Helix's prompt once it shows. Once a command ran, the empty prompt shows that
    /// one behind it, as a hint.
    pub(super) fn fill_prompt(&self, command: &str) -> Result<(), String> {
        self.wait(WAIT, |term| keyboard::bottom_row(term).starts_with(':').then_some(()))
            .ok_or("0 prompt in 3 s (`:` bound to another command?)")?;
        self.write(format!("\x1b[200~{command}\x1b[201~\r").into_bytes());

        Ok(())
    }
}

/// FILE's path inside the single quotes of a command of Helix.
/// Security: Helix runs `%sh{…}` in a command unless it is in single quotes, and a control
/// character would end the line: a file's name must never become a command.
pub(super) fn quoted(file: &Path) -> Result<String, String> {
    let path = file.display().to_string();
    if path.contains(char::is_control) {
        return Err("a control character in the file's name".into());
    }

    Ok(path.replace('\'', "''"))
}

/// The commands that show FILE at LINE as it is on disk: an open buffer keeps the text it read
/// before an agent's edit, so it closes first (0 `!`: one with unsaved edits stays).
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
