//! The quick modal (alt+m) of the start screen and the thread view: codehead's, the host's and the screen's commands.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders, Clear, Paragraph};

use crate::ui::theme;
use crate::ui::thread_card::{self, Card};

/// A tab of the start screen the menu opens.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum Home {
    New,
    Settings,
    /// The sequences tab, a sequence open on its rail.
    Sequences(Option<String>),
}

/// What the host does after a key / click.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    /// Menu stays open.
    None,
    Close,
    /// One level up: the small menu this one was opened from.
    Up,
    /// The start screen as it was (home).
    Back,
    Home(Home),
    /// A notification: thread CARD, scrolled to its message of time TS.
    Jump(Box<Card>, u64),
    /// Quick command of the host (its id).
    Command(usize),
}

/// Quick command of the host: label, hotkey hint, id, section (a heading row over each section).
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Item {
    pub label: String,
    pub key: String,
    pub id: usize,
    pub section: &'static str,
}

pub(crate) struct Menu {
    items: Vec<Item>,
    qcursor: usize,
    /// The list's 1st line in view.
    qoffset: usize,
    layout: MenuLayout,
    title: &'static str,
    /// Opened from a smaller menu: esc and ← go back to it.
    child: bool,
}

/// Quick ids of the menu's own commands.
const NEW: usize = usize::MAX;
const SETTINGS: usize = usize::MAX - 1;
const HOME: usize = usize::MAX - 3;

/// Quick id of a row that names a key of the host's screen: enter on it runs nothing.
const KEY_ROW: usize = usize::MAX - 4;

impl Item {
    /// A key of the host's screen and what it does there.
    pub(crate) fn key_row(key: &str, label: &str, section: &'static str) -> Item {
        Item {
            label: label.to_string(),
            key: key.to_string(),
            id: KEY_ROW,
            section,
        }
    }

    /// The key rows of HINTS, a hint line (`key: label · key`).
    pub(crate) fn key_rows(hints: &str, section: &'static str) -> Vec<Item> {
        hints
            .split(" · ")
            .map(str::trim)
            .filter(|hint| !hint.is_empty())
            .map(|hint| {
                let (key, label) = hint.split_once(": ").unwrap_or((hint, ""));

                Item::key_row(key, label, section)
            })
            .collect()
    }
}

fn builtins() -> Vec<Item> {
    vec![
        Item {
            label: "new thread: start screen, new tab".into(),
            key: "n".into(),
            id: NEW,
            section: "codehead",
        },
        Item {
            label: "home: the start screen (thread view: esc esc, home)".into(),
            key: "h".into(),
            id: HOME,
            section: "codehead",
        },
        Item {
            label: "settings: start screen, settings tab".into(),
            key: ",".into(),
            id: SETTINGS,
            section: "codehead",
        },
    ]
}

/// The codehead commands, then ITEMS. A row whose key an earlier row has shows none: the key runs the earlier one.
fn rows(items: Vec<Item>) -> Vec<Item> {
    let mut all = builtins();

    for mut item in items {
        let taken = |row: &Item| row.id != KEY_ROW && row.key == item.key;

        if item.id != KEY_ROW && item.key != "menu" && all.iter().any(taken) {
            item.key.clear();
        }

        all.push(item);
    }

    all
}

impl Menu {
    /// ITEMS: the host's quick commands (after the codehead commands).
    pub(crate) fn new(items: Vec<Item>) -> Menu {
        Menu {
            items: rows(items),
            qcursor: 0,
            qoffset: 0,
            layout: MenuLayout {
                rows: Vec::new(),
                frame: Rect::default(),
            },
            title: "quick",
            child: false,
        }
    }

    /// Opened from a smaller menu, under TITLE.
    pub(crate) fn child(items: Vec<Item>, title: &'static str) -> Menu {
        Menu {
            title,
            child: true,
            ..Menu::new(items)
        }
    }

    /// The host's quick commands again, they changed while the menu is open. The cursor stays on its command.
    pub(crate) fn set_items(&mut self, items: Vec<Item>) {
        let items = rows(items);
        if items == self.items {
            return;
        }

        let picked = self.items.get(self.qcursor).map(|item| (item.id, item.key.clone()));

        self.items = items;
        self.qcursor = picked
            .and_then(|(id, key)| self.items.iter().position(|item| item.id == id && item.key == key))
            .unwrap_or(0)
            .min(self.items.len() - 1);
    }

    fn run_item(&mut self, i: usize) -> Action {
        match self.items.get(i).map(|item| item.id) {
            Some(NEW) => Action::Home(Home::New),
            Some(HOME) => Action::Back,
            Some(SETTINGS) => Action::Home(Home::Settings),
            Some(KEY_ROW) | None => Action::None,
            Some(id) => Action::Command(id),
        }
    }

    /// Row under AT (hover).
    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        self.layout
            .rows
            .iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|(rect, _)| *rect)
    }

    fn row_style(highlighted: bool) -> (Style, Style) {
        if highlighted {
            (
                Style::default().fg(theme::pal().on_accent).add_modifier(Modifier::BOLD),
                Style::default().fg(theme::pal().on_accent),
            )
        } else {
            (theme::accent(), theme::text())
        }
    }
}

#[cfg(test)]
#[path = "quick_menu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "quick_menu_render_tests.rs"]
mod render_tests;

mod draw_quick;
mod key;
mod mouse;
mod render;

struct MenuLayout {
    /// Last draw: rows (clicks), the modal's bounds.
    rows: Vec<(Rect, usize)>,
    frame: Rect,
}
