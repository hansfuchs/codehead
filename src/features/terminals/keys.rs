//! The keys of a terminal and the end question.

use super::{Outcome, Pane, Place};
use crate::domain::terminals;
use crate::infra::config;
use crate::infra::pty::{Pty, key_bytes};
use alacritty_terminal::grid::Scroll;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

impl Pane {
    /// KEY on the code tab; `Pass`: the editor's or codehead's.
    pub(crate) fn key(&mut self, key: &KeyEvent, place: &Place) -> Outcome {
        if config::is_terminal_key(key) {
            return self.toggle(place);
        }

        if let Some(number) = self.ending {
            return self.ending_key(key, place, number);
        }

        if !self.has_keys(place) || place.pending {
            return Outcome::Pass;
        }

        self.shell_key(key, place)
    }

    /// Between the editor and the terminal.
    fn toggle(&mut self, place: &Place) -> Outcome {
        self.ending = None;

        if self.has_keys(place) {
            self.keys = false;
            return Outcome::Editor;
        }

        self.show(place)
    }

    fn ending_key(&mut self, key: &KeyEvent, place: &Place, number: usize) -> Outcome {
        match key.code {
            KeyCode::Enter => return self.end_now(place, number),
            KeyCode::Esc => self.ending = None,
            _ => {}
        }

        Outcome::Taken
    }

    fn shell_key(&mut self, key: &KeyEvent, place: &Place) -> Outcome {
        let paged = match key.code {
            KeyCode::PageUp => Some(Scroll::PageUp),
            KeyCode::PageDown => Some(Scroll::PageDown),
            _ => None,
        }
        .filter(|_| key.modifiers == KeyModifiers::SHIFT);
        let size = self.size();

        terminals::with(place.dir, |all| match all.now().map(|terminal| &terminal.pty) {
            Some(Some(pty)) => send_key(pty, *key, paged),
            Some(None) if key.code == KeyCode::Enter => all.again(size),
            _ => {}
        });

        Outcome::Taken
    }

    /// TEXT goes to the terminal as a paste; false: the terminals do not have the keys.
    pub(crate) fn paste(&mut self, text: &str, place: &Place) -> bool {
        if !self.has_keys(place) {
            return false;
        }

        if self.floats() || self.marked.is_some() || place.pending {
            return true;
        }

        terminals::with(place.dir, |all| {
            let pty = all.now()?.pty.as_ref()?;

            type_into(pty, pty.paste_bytes(text));
            Some(())
        });

        true
    }
}

/// KEY to PTY's program, or its output moves as PAGED says.
fn send_key(pty: &Pty, key: KeyEvent, paged: Option<Scroll>) {
    if let Some(scroll) = paged {
        pty.term.lock().scroll_display(scroll);
        return;
    }

    if let Some(bytes) = key_bytes(key, pty.mode()) {
        type_into(pty, bytes);
    }
}

/// BYTES to PTY's program; what the owner types shows at the end of the output.
fn type_into(pty: &Pty, bytes: Vec<u8>) {
    let mut term = pty.term.lock();

    term.scroll_display(Scroll::Bottom);
    term.selection = None;
    drop(term);

    pty.write(bytes);
}
