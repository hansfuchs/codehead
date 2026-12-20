//! The owner's keys on their way into a Helix while an agent has files in it: Helix has 0 lock
//! for a file, so a key that could change a locked one never gets there. Before such a key
//! codehead asks Helix where the cursor is; with 0 file locked every key passes at once.
//!
//! shortcut: a rename of the language server started in an own file changes a locked one's buffer
//! too (unsaved text, so 0 reload takes it), until Helix can say which files a command touches.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton};

use super::claims::locks;
use super::helix::{ANSWER, Here};
use super::keyboard::Keyboard;
use super::locks::Stale;
use super::private_keys::Private;

/// Until then a half typed command shows: asked before, codehead's own key would break it.
const SHOWN: Duration = Duration::from_millis(40);

/// What the owner did.
#[derive(Clone, Copy, Debug)]
pub(super) enum Input {
    Key(KeyEvent),
    Paste,
    Press(MouseButton),
    /// The wheel, a drag, a button that goes up.
    Pointer,
    /// The key or paste that closed the live view: only text lands, the owner did not see where
    /// a command would go.
    First,
}

/// What the last answers and keys say about the cursor.
#[derive(Default)]
pub(super) struct Guard {
    here: Option<Here>,
    /// A key since then can have changed the file or the mode.
    old: bool,
    /// The owner's config has commands on plain keys in insert mode (`jk`); None: not looked yet.
    remapped: Option<bool>,
    /// A list opened from a locked file has the keys.
    listing: bool,
    /// The 1st key of 2 in a locked file.
    prefix: Option<char>,
    /// Keys left of a command Helix does not show as half typed (`"ay`).
    unseen: u8,
    written: Option<Instant>,
}

/// Whose the file with the cursor is.
enum Whose {
    Owner,
    /// Locked for an agent.
    Agent(PathBuf),
    /// The owner's again, but the editor still shows it as it was before the agent.
    Old(Stale),
}

impl Guard {
    /// The cursor can be anywhere.
    pub(super) fn forget(&mut self) {
        self.old = true;
    }

    /// KEY is text for the file Helix named last: it can't leave it.
    fn types(&mut self, key: &KeyEvent) -> bool {
        !self.old
            && self.mode() == Some('i')
            && key.modifiers.difference(KeyModifiers::SHIFT).is_empty()
            && !*self.remapped.get_or_insert_with(super::helix_theme::insert_remaps)
    }

    fn mode(&self) -> Option<char> {
        self.here.as_ref().map(|here| here.mode)
    }

    fn whose(&self, root: &Path) -> Whose {
        let Some(here) = &self.here else { return Whose::Owner };
        let inside = |file: &Path| file.strip_prefix(root).is_ok_and(|name| here.is_in(name));
        if let Some(file) = locks().locked_in(root).into_iter().find(|file| inside(file)) {
            return Whose::Agent(file);
        }

        locks()
            .stale_in(root)
            .into_iter()
            .find(|stale| inside(&stale.file))
            .map_or(Whose::Owner, Whose::Old)
    }
}

impl Keyboard {
    /// BYTES are text: in an agent's file they go nowhere, with a MODE outside of it neither.
    fn text(&self, guard: &mut Guard, bytes: Vec<u8>, mode: Option<char>) {
        let known = self.look(guard);

        if known && (mode.is_none() || guard.mode() == mode) && self.may_type(guard) {
            self.pass(guard, bytes);
        }
    }

    /// BYTES, the owner's INPUT, to Helix: unless they would change a file an agent has.
    pub(super) fn guarded(&self, guard: &mut Guard, input: Input, bytes: Vec<u8>) {
        if matches!(input, Input::First) {
            self.text(guard, bytes, Some('i'));
            return;
        }

        if !locks().guards(&self.root) {
            *guard = Guard::default();
            self.write(bytes);
            return;
        }

        match input {
            Input::Key(key) => self.guarded_key(guard, key, bytes),
            Input::Paste => self.text(guard, bytes, None),
            // it pastes wherever the mouse is
            Input::Press(MouseButton::Middle) => locks().dropped(Instant::now()),
            Input::Press(_) => {
                guard.forget();
                self.pass(guard, bytes);
            }
            Input::Pointer | Input::First => self.write(bytes),
        }
    }

    fn guarded_key(&self, guard: &mut Guard, key: KeyEvent, bytes: Vec<u8>) {
        if guard.listing {
            guard.listing = !closes_list(&key);
            guard.forget();
            self.pass(guard, bytes);
            return;
        }

        if key.code == KeyCode::Esc {
            guard.prefix = None;
            guard.unseen = 0;
            self.pass(guard, bytes);
            return;
        }

        if !guard.types(&key) && !self.look(guard) {
            return;
        }

        if let Whose::Agent(file) = guard.whose(&self.root) {
            self.locked_key(guard, key, &file);
            return;
        }

        if !self.may_type(guard) {
            return;
        }

        if guard.types(&key) {
            self.write(bytes);
            return;
        }

        let idle = guard.unseen == 0 && guard.mode() != Some('i');
        let macros = guard.unseen < 2 && guard.mode() != Some('i') && matches!(key.code, KeyCode::Char('Q' | 'q'));

        // one recorded now would hold codehead's own keys, one replayed can go into a locked file
        if macros && self.idle() && !self.prompts() {
            guard.unseen = 0;
            locks().dropped(Instant::now());
            return;
        }

        guard.unseen = match key.code {
            KeyCode::Char('"') if idle => 2,
            _ => guard.unseen.saturating_sub(1),
        };

        self.pass(guard, bytes);
    }

    fn pass(&self, guard: &mut Guard, bytes: Vec<u8>) {
        self.write(bytes);
        guard.old = true;
        guard.written = Some(Instant::now());
    }

    /// The cursor's file, asked again; the last answer counts while a half typed command or a
    /// prompt has the keys. False: Helix is too busy to say, the key goes nowhere.
    fn look(&self, guard: &mut Guard) -> bool {
        if guard.unseen > 0 {
            return true;
        }

        if let Some(written) = guard.written {
            std::thread::sleep(SHOWN.saturating_sub(written.elapsed()));
        }

        let elsewhere = || !self.idle() || self.prompts();
        if elsewhere() {
            return true;
        }

        if let Some(here) = self.here(ANSWER) {
            guard.here = Some(here);
            guard.old = false;
            return true;
        }

        let known = elsewhere();

        if !known {
            locks().dropped(Instant::now());
        }

        known
    }

    /// Text can go into the cursor's file; one that is old on the screen is read again first.
    fn may_type(&self, guard: &Guard) -> bool {
        match guard.whose(&self.root) {
            Whose::Owner => true,
            Whose::Agent(_) => {
                locks().dropped(Instant::now());
                false
            }
            Whose::Old(stale) => {
                super::claims::reread(self, &[stale]);
                true
            }
        }
    }

    /// KEY in FILE, which an agent has: only what moves gets through.
    fn locked_key(&self, guard: &mut Guard, key: KeyEvent, file: &Path) {
        let insert = guard.mode() == Some('i');

        let private = match (guard.prefix.take(), key.code) {
            (Some('w'), _) => Some(Private::NextView),
            (Some(_), KeyCode::Char('f')) => Some(Private::Files),
            (Some(_), KeyCode::Char('b')) => Some(Private::Buffers),
            (Some(_), _) => None,
            (None, KeyCode::Enter) if key.modifiers == KeyModifiers::CONTROL => {
                locks().take_back(file, Instant::now());
                return;
            }
            (None, KeyCode::Char('w')) if key.modifiers == KeyModifiers::CONTROL => {
                guard.prefix = Some('w');
                return;
            }
            (None, KeyCode::Char(' ')) if !insert => {
                guard.prefix = Some(' ');
                return;
            }
            (None, _) => motion(&key, insert),
        };

        let Some(private) = private else {
            locks().dropped(Instant::now());
            return;
        };

        self.press(private.key());
        guard.old = true;
        guard.listing = matches!(private, Private::Files | Private::Buffers);
        guard.written = Some(Instant::now());
    }
}

/// The motion KEY is in Helix's own keymap; INSERT: a letter is text.
fn motion(key: &KeyEvent, insert: bool) -> Option<Private> {
    let plain = key.modifiers.difference(KeyModifiers::SHIFT).is_empty();
    let control = key.modifiers == KeyModifiers::CONTROL;

    match key.code {
        KeyCode::Up => Some(Private::Up),
        KeyCode::Down => Some(Private::Down),
        KeyCode::Left => Some(Private::Left),
        KeyCode::Right => Some(Private::Right),
        KeyCode::PageUp => Some(Private::PageUp),
        KeyCode::PageDown => Some(Private::PageDown),
        KeyCode::Char('u' | 'b') if control => Some(Private::PageUp),
        KeyCode::Char('d' | 'f') if control => Some(Private::PageDown),
        KeyCode::Char('h') if plain && !insert => Some(Private::Left),
        KeyCode::Char('j') if plain && !insert => Some(Private::Down),
        KeyCode::Char('k') if plain && !insert => Some(Private::Up),
        KeyCode::Char('l') if plain && !insert => Some(Private::Right),
        _ => None,
    }
}

/// KEY picks a row of Helix's list, or leaves it (esc, ctrl+c).
fn closes_list(key: &KeyEvent) -> bool {
    match key.code {
        KeyCode::Esc | KeyCode::Enter => true,
        KeyCode::Char('s' | 'v' | 'c') => key.modifiers == KeyModifiers::CONTROL,
        _ => false,
    }
}

#[cfg(test)]
#[path = "code_guard_tests.rs"]
mod tests;
