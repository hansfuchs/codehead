//! What the editor of the code tab knows: the file, the lines, the selection, the files with
//! unsaved edits. Asked off the UI thread; an editor that does not answer is never guessed for.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

use super::editors::Open;
use super::session::Session;

/// Lines of a file, as the owner has them in front of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
    /// From the checkout on, as the editor names it.
    pub file: String,
    pub first: u32,
    pub last: u32,
    /// The selected text; empty: 0 selection, the cursor's line.
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Known {
    pub place: Option<Place>,
    /// None: the editor did not answer, so any file can have unsaved edits.
    pub unsaved: Option<Vec<String>>,
}

impl Session {
    /// codehead can ask this editor (the owner's own command: never).
    pub(crate) fn answers(&self) -> bool {
        self.neovim().is_some() || self.worn.is_some()
    }

    /// The socket of a Neovim.
    pub(super) fn neovim(&self) -> Option<PathBuf> {
        self.editor.socket.clone().filter(|_| self.editor.open == Open::Remote)
    }

    /// HELIX or NEOVIM asked off the UI thread; its answer. None: an editor that takes 0 question.
    fn asked<T: Send + 'static>(
        &self,
        helix: impl FnOnce(&super::keyboard::Keyboard) -> T + Send + 'static,
        neovim: impl FnOnce(&Path) -> T + Send + 'static,
    ) -> Option<Receiver<T>> {
        if !self.answers() {
            return None;
        }

        let (answer, answered) = channel();

        if self.neovim().is_some() {
            self.aside(move |socket| tell(&answer, neovim(socket)));
        } else {
            self.run(move |keyboard| tell(&answer, helix(keyboard)));
        }

        Some(answered)
    }

    /// The place in front of the owner, the files with unsaved edits.
    pub(crate) fn know(&self) -> Option<Receiver<Known>> {
        self.asked(super::keyboard::Keyboard::know, super::neovim::know)
    }

    /// Every unsaved edit to the disk: the files that still have some after it (None: 0 answer).
    pub(crate) fn save(&self) -> Option<Receiver<Option<Vec<String>>>> {
        self.asked(super::keyboard::Keyboard::save, super::neovim::save)
    }
}

fn tell<T>(answer: &Sender<T>, told: T) {
    let _ = answer.send(told);

    crate::infra::bus::changed();
}
