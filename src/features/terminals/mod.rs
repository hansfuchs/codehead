//! The code tab's terminals: a column at the right or a panel at the bottom, both keyboard and mouse.

mod actions;
mod chips;
mod floats;
mod keys;
mod layout;
mod mouse;
mod panel;
mod title;

pub(crate) use actions::Act;
pub(crate) use chips::{Chip, Chips, chips};
pub(crate) use floats::Listed;
pub(crate) use layout::{Layout, SHEET_ROWS, Shape, Wants, has_column, layout};

use crate::domain::terminals::{self, Terminal, Terminals};
use crate::infra::config;
use crate::ui::dissolve::Dissolve;
use ratatui::layout::Rect;
use std::path::{Path, PathBuf};

/// Whose terminals, and what is around them.
#[derive(Clone, Copy)]
pub(crate) struct Place<'a> {
    pub dir: &'a Path,
    /// Its worktree is still being made.
    pub pending: bool,
    /// What the hints call the pane at the right: `chat`, `form`.
    pub chat: &'static str,
}

/// What the screen does after a key or a click.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Taken,
    /// Not for the terminals.
    Pass,
    /// The editor gets the keys.
    Editor,
    /// The chat or form gets the keys and this text as a draft.
    Draft(String),
    Open(PathBuf),
    Say(String),
    /// The code tab's menu, which lists the terminals.
    Menu,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Drag {
    /// The pane's edge: its place and the shape when the drag began; not MOVED it is a click.
    Size { edge: u16, shape: Shape, moved: bool },
    /// A selection in the output.
    Text,
    /// The program in the terminal gets the drag.
    Program,
}

/// Where a click does what.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    Do(Act),
    Go(usize),
    Pick,
    Editor,
    /// `enter` of the end question, `esc`.
    EndIt,
    KeepIt,
    /// A new try of the terminal with this number.
    Again(usize),
    Float,
}

/// The terminals' pane on 1 screen.
#[derive(Default)]
pub(crate) struct Pane {
    keys: bool,
    /// Shown before its worktree is there.
    waiting: bool,
    /// The shape while a drag changes it; else the settings hold it.
    shape: Option<Shape>,
    marked: Option<usize>,
    ending: Option<usize>,
    drag: Option<Drag>,
    layout: Layout,
    body: Rect,
    /// The tiles as drawn: (terminal, area).
    tiles: Vec<(usize, Rect)>,
    hits: Vec<(Rect, Hit)>,
    dissolve: Dissolve,
}

impl Pane {
    pub(crate) fn open(&self, place: &Place) -> bool {
        self.waiting || (!place.pending && terminals::with(place.dir, |all| all.open))
    }

    /// The keys go to a terminal or the end question.
    pub(crate) fn has_keys(&self, place: &Place) -> bool {
        self.floats() || (self.keys && self.open(place))
    }

    /// The end question is open.
    pub(crate) fn floats(&self) -> bool {
        self.ending.is_some()
    }

    /// The menu's cursor is on terminal NUMBER: the pane shows it, its actions mean it.
    pub(crate) fn mark(&mut self, number: usize) {
        self.marked = Some(number);
    }

    pub(crate) fn marked(&self) -> Option<usize> {
        self.marked
    }

    /// The marked terminal ended by itself.
    pub(crate) fn lost_mark(&self, place: &Place) -> bool {
        self.marked
            .is_some_and(|number| terminals::with(place.dir, |all| all.at(number).is_none()))
    }

    /// The keys go to a terminal's program.
    pub(crate) fn typing(&self, place: &Place) -> bool {
        self.has_keys(place) && !self.floats()
    }

    /// The screen shows something else: no terminal is on it, so none wakes a frame.
    pub(crate) fn away(&mut self, place: &Place) {
        self.leave();

        terminals::with(place.dir, |all| {
            all.all
                .iter()
                .filter_map(|terminal| terminal.pty.as_ref())
                .for_each(|pty| pty.hide(true));
        });
    }

    pub(crate) fn shape(&self) -> Shape {
        let (bottom, wider, taller) = config::terminals();

        self.shape.unwrap_or(Shape { bottom, wider, taller })
    }

    /// The keys go elsewhere.
    pub(crate) fn leave(&mut self) {
        self.cancel();
        self.keys = false;
    }

    /// 0 terminal is marked, 0 question is open.
    pub(crate) fn cancel(&mut self) {
        self.marked = None;
        self.ending = None;
    }

    /// Shows the terminals, a first one if there is none, and gives them the keys.
    pub(crate) fn show(&mut self, place: &Place) -> Outcome {
        self.cancel();
        self.keys = true;

        if place.pending {
            self.waiting = true;
            return Outcome::Taken;
        }

        let size = self.size();

        let added = terminals::with(place.dir, |all| {
            all.open = true;
            open_first(all, size)
        });

        said(added)
    }

    pub(crate) fn hide(&mut self, place: &Place) -> Outcome {
        self.cancel();
        self.waiting = false;
        terminals::with(place.dir, |all| all.open = false);

        if std::mem::take(&mut self.keys) {
            Outcome::Editor
        } else {
            Outcome::Taken
        }
    }

    /// The terminal a click on a failure means, else the last one.
    pub(crate) fn show_missed(&mut self, place: &Place) -> Outcome {
        terminals::with(place.dir, |all| {
            all.go(all.missed().map_or(all.current, |(number, _)| number));
        });

        self.show(place)
    }

    /// Terminal NUMBER gets the keys.
    pub(crate) fn go(&mut self, place: &Place, number: usize) -> Outcome {
        terminals::with(place.dir, |all| {
            all.go(number);
            all.open = true;
        });

        self.cancel();
        self.keys = true;

        Outcome::Taken
    }

    /// The terminal drawn as the current one: the marked one, else the current one.
    fn at(&self, all: &Terminals) -> usize {
        self.marked.unwrap_or(all.current)
    }

    /// Takes over the places of this frame: sizes, what the owner sees now, who draws.
    pub(crate) fn place(&mut self, layout: Layout, body: Rect, place: &Place) {
        self.layout = layout;
        self.body = body;
        self.tiles.clear();
        self.hits.clear();

        if place.pending {
            return;
        }

        if std::mem::take(&mut self.waiting) {
            let keys = self.keys;

            self.show(place);
            self.keys = keys;
        }

        terminals::with(place.dir, |all| self.place_all(all));
    }

    fn place_all(&mut self, all: &mut Terminals) {
        self.keys &= all.open;
        self.ending = self.ending.filter(|number| runs(all, *number));

        if all.open {
            self.tiles = self.tiles_of(all);
        }

        for terminal in &mut all.all {
            let tile = self.tiles.iter().find(|(number, _)| *number == terminal.number);

            place_one(terminal, tile.map(|(_, area)| *area));
        }
    }

    fn tiles_of(&self, all: &Terminals) -> Vec<(usize, Rect)> {
        let shown = self.at(all);
        let group = all.group(shown);
        let at = group.iter().position(|number| *number == shown).unwrap_or(0);

        self.layout
            .tiles(group.len(), at)
            .into_iter()
            .map(|(at, area)| (group[at], area))
            .collect()
    }

    /// The columns and lines a new terminal starts with: the next frame gives it its own.
    fn size(&self) -> (u16, u16) {
        self.tiles.first().map_or((80, 24), |(_, tile)| {
            let text = layout::text(*tile);

            (text.width, text.height)
        })
    }
}

fn open_first(all: &mut Terminals, size: (u16, u16)) -> Result<(), &'static str> {
    if all.all.is_empty() {
        all.add(false, size)
    } else {
        Ok(())
    }
}

/// TERMINAL is on screen in TILE, or not at all.
fn place_one(terminal: &mut Terminal, tile: Option<Rect>) {
    if let Some(pty) = &terminal.pty {
        pty.hide(tile.is_none());
    }

    let Some(text) = tile.map(layout::text) else {
        return;
    };

    terminal.look();

    if let Some(pty) = &terminal.pty {
        pty.resize(text.width, text.height);
    }
}

/// A command runs in terminal NUMBER now.
fn runs(all: &Terminals, number: usize) -> bool {
    all.at(number).is_some_and(|terminal| terminal.running().is_some())
}

fn said(result: Result<(), &'static str>) -> Outcome {
    result.map_or_else(|error| Outcome::Say(error.to_string()), |()| Outcome::Taken)
}

#[cfg(test)]
#[path = "terminals_pane_tests.rs"]
mod tests;
