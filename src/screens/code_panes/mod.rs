//! What is beside the code tab's editor, on both screens: the chat or form, the terminals, the menu.

mod menu;
mod menu_draw;

use crate::features::code::host_key;
use crate::features::terminals::{Chip, Chips, Layout, Outcome, Pane, Place, Wants, chips, layout};
use crate::infra::config;
use menu::CodeMenu;
use ratatui::crossterm::event::{KeyEvent, MouseEvent};
use ratatui::layout::{Position, Rect};
use std::path::PathBuf;

/// The part of the code tab that has the keys. `Chat`: the start screen's form too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Keys {
    Editor,
    Chat,
    Terminal,
}

/// What the screen does after a key or a click.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// Not for these panes.
    Pass,
    Taken,
    Keys(Keys),
    /// The chat gets the keys and this text, unsent.
    Draft(String),
    Open(PathBuf),
    Say(String),
    /// The whole quick menu.
    Commands,
    /// A letter that is no row of the menu: its row of the whole one.
    Letter(char),
}

#[derive(Default)]
pub(crate) struct CodePanes {
    pub terminals: Pane,
    /// The chat stays beside the editor until the owner hides it, whoever has the keys.
    pub chat: bool,
    /// The chat got the keys from the terminals: hidden, it gives them back.
    from_terminal: bool,
    pub layout: Layout,
    pub chips: Chips,
    body: Rect,
    menu: Option<CodeMenu>,
}

/// Why alt+1 does nothing in the editor; BESIDE: what it showed before.
pub(crate) fn editor_has_keys(beside: &str) -> String {
    format!(
        "alt+1 is the editor now. {} c shows the {beside}.",
        config::quick_key().label
    )
}

fn beside(place: &Place) -> &'static str {
    if place.chat == "chat" {
        "chat"
    } else {
        "new-thread form"
    }
}

impl CodePanes {
    /// The footer's keys while the editor or a terminal has the keys; TABS: the keys that leave the code tab.
    pub(crate) fn hints(&self, keys: Keys, tabs: &str) -> String {
        let [sidebar, quick] = config::host_key_labels();
        let terminal = config::terminal_key().label;

        if self.menu.is_some() {
            return format!("↑↓: move · enter: run · {quick}: all commands · esc: close");
        }

        if self.terminals.floats() {
            return String::new();
        }

        if keys == Keys::Terminal {
            return format!("{terminal}: editor · {quick}: menu · {tabs}");
        }

        format!("{terminal}: terminal · {quick}: menu · {sidebar}: threads · {tabs}")
    }

    /// The panes' places in BODY; the chat is usable from `CHAT_ROWS` on.
    pub(crate) fn place(&mut self, body: Rect, keys: Keys, chat_rows: u16, place: &Place) {
        self.settle_menu(place);
        self.chat |= keys == Keys::Chat;
        self.body = body;
        self.layout = layout(
            body,
            Wants {
                chat: self.chat.then_some(chat_rows),
                chat_keys: keys == Keys::Chat,
                terminals: self.terminals.open(place),
                terminal_keys: keys == Keys::Terminal,
                shape: self.terminals.shape(),
            },
        );
        self.terminals.place(self.layout, body, place);
    }

    /// The keys go from WAS to the chat.
    pub(crate) fn focus_chat(&mut self, was: Keys) {
        if was != Keys::Chat {
            self.from_terminal = was == Keys::Terminal;
        }

        self.chat = true;
        self.terminals.leave();
    }

    pub(crate) fn back_to_terminal(&mut self) {
        self.from_terminal = true;
    }

    /// KEY while no other menu is open; KEYS: who has them now.
    pub(crate) fn key(&mut self, key: &KeyEvent, keys: Keys, tabs: usize, place: &Place) -> Step {
        if self.menu.is_some() {
            self.settle_menu(place);
            return self.menu_key(key, keys, tabs, place);
        }

        let quick = if keys == Keys::Chat {
            config::is_quick_key(key)
        } else {
            // ctrl+i is the program's
            config::quick_key().matches(key)
        };

        if quick {
            self.open_menu(place);
            return Step::Taken;
        }

        if host_key(key, tabs) {
            self.terminals.cancel();
            return Step::Pass;
        }

        let outcome = self.terminals.key(key, place);

        self.step(outcome, place)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent, keys: Keys, place: &Place) -> Step {
        if self.menu.is_some() {
            self.settle_menu(place);
            return self.menu_mouse(event, keys, place);
        }

        let outcome = self.terminals.mouse(event, place);

        self.step(outcome, place)
    }

    fn step(&mut self, outcome: Outcome, place: &Place) -> Step {
        match outcome {
            Outcome::Taken if self.terminals.typing(place) => Step::Keys(Keys::Terminal),
            Outcome::Taken => Step::Taken,
            Outcome::Pass => Step::Pass,
            Outcome::Editor => Step::Keys(Keys::Editor),
            Outcome::Draft(text) => Step::Draft(text),
            Outcome::Open(path) => Step::Open(path),
            Outcome::Say(text) => Step::Say(text),
            Outcome::Menu => {
                self.open_menu(place);
                Step::Taken
            }
        }
    }

    /// Shows the chat, goes to it or hides it.
    fn toggle_chat(&mut self, keys: Keys, place: &Place) -> Step {
        if !self.chat || keys != Keys::Chat {
            return Step::Keys(Keys::Chat);
        }

        self.chat = false;

        if self.from_terminal && self.terminals.open(place) {
            let outcome = self.terminals.show(place);

            return self.step(outcome, place);
        }

        Step::Keys(Keys::Editor)
    }

    fn toggle_terminals(&mut self, keys: Keys, place: &Place) -> Step {
        let outcome = if keys == Keys::Terminal && self.terminals.typing(place) {
            self.terminals.hide(place)
        } else {
            self.terminals.show(place)
        };

        self.step(outcome, place)
    }

    /// The chips of a bar WIDTH wide; NAME: the chat's, None on the other tabs.
    pub(crate) fn update_chips(&mut self, name: Option<&str>, width: u16, place: &Place) {
        let open = name.is_some() && self.terminals.open(place);

        self.chips = chips(place, name.map(|name| (name, self.chat)), open, width);
    }

    /// A click at AT on a chip of the code tab.
    pub(crate) fn click_chip(&mut self, at: Position, keys: Keys, place: &Place) -> Step {
        let Some(chip) = self.chips.at(at) else {
            return Step::Pass;
        };

        self.terminals.cancel();

        match chip {
            Chip::Chat => self.toggle_chat(keys, place),
            Chip::Terminals => self.toggle_terminals(keys, place),
            Chip::Failed => self.show_missed(place),
        }
    }

    pub(crate) fn show_missed(&mut self, place: &Place) -> Step {
        let outcome = self.terminals.show_missed(place);

        self.step(outcome, place)
    }

    pub(crate) fn show_terminals(&mut self, place: &Place) -> Step {
        let outcome = self.terminals.show(place);

        self.step(outcome, place)
    }
}
