//! What the actions row and the menu's letters do.

use super::layout::{NARROW, has_column};
use super::{Outcome, Pane, Place, Shape, runs, said};
use crate::domain::terminals::{self, FULL, MOST};
use crate::infra::config;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    New,
    Tile,
    End,
    Hide,
    Draft,
    Output,
    Move,
}

impl Pane {
    pub(crate) fn act(&mut self, act: Act, place: &Place) -> Outcome {
        match act {
            Act::Hide => self.hide(place),
            Act::Move => self.change_place(),
            _ if place.pending => Outcome::Taken,
            Act::New => self.add(place, false),
            Act::Tile => self.tile(place),
            Act::End => self.end(place),
            Act::Draft => self.draft(place),
            Act::Output => self.output(place),
        }
    }

    fn add(&mut self, place: &Place, tiled: bool) -> Outcome {
        let size = self.size();

        let added = terminals::with(place.dir, |all| {
            all.add(tiled, size)?;
            all.open = true;

            Ok(())
        });

        // refused: the menu stays with its mark
        if added.is_ok() {
            self.cancel();
            self.keys = true;
        }

        said(added)
    }

    /// Another tile of the shown group has its room; hidden, its room is not known yet.
    pub(crate) fn has_room(&self, all: &terminals::Terminals) -> bool {
        self.layout.panel.is_empty() || all.group(self.at(all)).len() < self.layout.fits()
    }

    fn tile(&mut self, place: &Place) -> Outcome {
        let (count, room, at) = terminals::with(place.dir, |all| (all.all.len(), self.has_room(all), self.at(all)));
        if count >= MOST {
            return Outcome::Say(FULL.to_string());
        }

        if !room {
            return self.no_room();
        }

        self.go(place, at);
        self.add(place, true)
    }

    fn no_room(&self) -> Outcome {
        let least = if self.layout.side { "8 lines" } else { "40 columns" };

        Outcome::Say(format!(
            "No room for another tile: each keeps {least}. + new opens a terminal of its own instead."
        ))
    }

    /// Ends the terminal; asks first while a command runs in it.
    fn end(&mut self, place: &Place) -> Outcome {
        let at = terminals::with(place.dir, |all| self.at(all));

        self.go(place, at);

        if terminals::with(place.dir, |all| runs(all, at)) {
            self.ending = Some(at);
            return Outcome::Taken;
        }

        self.end_now(place, at)
    }

    pub(super) fn end_now(&mut self, place: &Place, number: usize) -> Outcome {
        self.ending = None;

        let open = terminals::with(place.dir, |all| {
            all.end(number);
            all.open
        });
        if open {
            return Outcome::Taken;
        }

        self.keys = false;

        Outcome::Editor
    }

    /// The lines it shows, or its selection, as a draft: only the owner sends it.
    fn draft(&mut self, place: &Place) -> Outcome {
        let (at, text) = terminals::with(place.dir, |all| {
            let at = self.at(all);
            let text = all
                .at(at)
                .map(|terminal| terminal.selected().unwrap_or_else(|| terminal.visible()));

            (at, text.unwrap_or_default())
        });
        if text.trim().is_empty() {
            return Outcome::Say(format!("Terminal {at} is empty."));
        }

        self.go(place, at);
        self.keys = false;

        Outcome::Draft(format!("terminal {at}:\n```\n{}\n```\n", text.trim_end()))
    }

    /// The whole output as a file in the editor.
    fn output(&mut self, place: &Place) -> Outcome {
        let written = terminals::with(place.dir, |all| {
            let at = self.at(all);

            all.output(at)
        });

        match written {
            Ok(path) => {
                self.leave();
                Outcome::Open(path)
            }
            Err(error) => Outcome::Say(error),
        }
    }

    fn change_place(&mut self) -> Outcome {
        self.ending = None;

        if !has_column(self.body.width) {
            return Outcome::Say(format!("The column on the right needs {} columns.", NARROW.1));
        }

        let shape = self.shape();

        let outcome = self.keep(Shape {
            bottom: !shape.bottom,
            ..shape
        });

        if matches!(outcome, Outcome::Taken) {
            self.marked = None;
        }

        outcome
    }

    /// SHAPE for every checkout, saved; unsaved it holds on this screen.
    pub(super) fn keep(&mut self, shape: Shape) -> Outcome {
        let place = if shape.bottom { "bottom" } else { "right" };
        let saved = config::save_plain(&[
            ("terminals", place.to_string()),
            ("terminals_width", shape.wider.to_string()),
            ("terminals_height", shape.taller.to_string()),
        ]);

        self.shape = saved.is_err().then_some(shape);

        saved.map_or_else(Outcome::Say, |()| Outcome::Taken)
    }
}
