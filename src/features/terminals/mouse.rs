//! Clicks, drags and the wheel on the terminals and what floats over them.

use super::layout::{self, resized};
use super::{Drag, Hit, Outcome, Pane, Place, Shape};
use crate::domain::terminals::{self, Terminal};
use crate::infra::clip;
use crate::infra::pty::{Pty, mouse_bytes};
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::TermMode;
use ratatui::crossterm::event::{KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

const WHEEL_LINES: i32 = 3;

impl Pane {
    /// `Pass`: the event is not on the terminals.
    pub(crate) fn mouse(&mut self, event: MouseEvent, place: &Place) -> Outcome {
        let at = Position::new(event.column, event.row);
        let down = event.kind == MouseEventKind::Down(MouseButton::Left);

        // a release outside the window never came
        if down {
            self.drag = None;
        }

        if let Some(drag) = self.drag {
            return self.dragged(drag, event, place);
        }

        if self.floats() {
            return self.float_mouse(event, at, place);
        }

        if self.layout.panel.is_empty() {
            return Outcome::Pass;
        }

        if down && let Some(hit) = self.hit(at) {
            return self.press(hit, place);
        }

        if down && self.on_edge(at) {
            self.drag = Some(Drag::Size {
                edge: self.along(self.layout.panel.as_position()),
                shape: self.shape(),
                moved: false,
            });
            return Outcome::Taken;
        }

        if !self.layout.panel.contains(at) {
            return Outcome::Pass;
        }

        self.tile_mouse(event, at, place)
    }

    fn hit(&self, at: Position) -> Option<Hit> {
        self.hits
            .iter()
            .rev()
            .find(|(area, _)| area.contains(at))
            .map(|(_, hit)| *hit)
    }

    fn on_edge(&self, at: Position) -> bool {
        let panel = self.layout.panel;

        panel.contains(at) && self.along(at) == self.along(panel.as_position())
    }

    /// Where AT is in the direction the edge moves.
    fn along(&self, at: Position) -> u16 {
        if self.layout.side { at.x } else { at.y }
    }

    fn float_mouse(&mut self, event: MouseEvent, at: Position, place: &Place) -> Outcome {
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.float_press(at, place),
            _ => Outcome::Taken,
        }
    }

    fn float_press(&mut self, at: Position, place: &Place) -> Outcome {
        if let Some(hit) = self.hit(at) {
            return self.press(hit, place);
        }

        self.cancel();

        Outcome::Taken
    }

    fn press(&mut self, hit: Hit, place: &Place) -> Outcome {
        match hit {
            Hit::Do(act) => self.act(act, place),
            Hit::Go(number) => self.go(place, number),
            Hit::Pick => Outcome::Menu,
            Hit::Editor => {
                self.keys = false;
                Outcome::Editor
            }
            Hit::EndIt => match self.ending {
                Some(number) => self.end_now(place, number),
                None => Outcome::Taken,
            },
            Hit::KeepIt => {
                self.ending = None;
                Outcome::Taken
            }
            Hit::Again => {
                let size = self.size();

                self.keys = true;
                terminals::with(place.dir, |all| all.again(size));
                Outcome::Taken
            }
            Hit::Float => Outcome::Taken,
        }
    }

    fn dragged(&mut self, drag: Drag, event: MouseEvent, place: &Place) -> Outcome {
        let up = matches!(event.kind, MouseEventKind::Up(_));

        if up {
            self.drag = None;
        }

        match drag {
            Drag::Size { edge, shape, moved } => self.drag_edge(edge, shape, moved, event, place),
            Drag::Text(anchor) => self.select(anchor, event, up, place),
            Drag::Program => {
                self.on_current(event, place, |pty, column, row| forward(pty, event, column, row));
                Outcome::Taken
            }
        }
    }

    fn drag_edge(&mut self, edge: u16, began: Shape, moved: bool, event: MouseEvent, place: &Place) -> Outcome {
        let up = matches!(event.kind, MouseEventKind::Up(_));
        let at = Position::new(event.column, event.row);
        let now = self.along(at);
        if !moved && now == edge {
            return self.edge_click(at, up, place);
        }

        let shape = resized(began, self.body, edge as i16 - now as i16);

        if up {
            return self.keep(shape);
        }

        self.shape = Some(shape);
        self.drag = Some(Drag::Size {
            edge,
            shape: began,
            moved: true,
        });

        Outcome::Taken
    }

    /// The edge at the bottom is also the tiles' title row: a click there goes to the tile.
    fn edge_click(&mut self, at: Position, up: bool, place: &Place) -> Outcome {
        let tile = self.tiles.iter().find(|(_, tile)| tile.contains(at));

        match tile.filter(|_| up).map(|(number, _)| *number) {
            Some(number) => self.go(place, number),
            None => Outcome::Taken,
        }
    }

    /// RUN with the current terminal's program and the event's cell in it, the nearest one from outside.
    fn on_current<R>(&self, event: MouseEvent, place: &Place, run: impl FnOnce(&Pty, u16, u16) -> R) -> Option<R> {
        terminals::with(place.dir, |all| {
            let (_, tile) = self.tiles.iter().find(|(number, _)| *number == all.current)?;
            let (column, row) = cell(layout::text(*tile), event);

            Some(run(all.now()?.pty.as_ref()?, column, row))
        })
    }

    /// Selects from ANCHOR to the event; the end of the drag copies it.
    fn select(&mut self, anchor: Point, event: MouseEvent, up: bool, place: &Place) -> Outcome {
        if !up {
            self.on_current(event, place, |pty, column, row| select_to(pty, anchor, column, row));
            return Outcome::Taken;
        }

        let text = terminals::with(place.dir, |all| all.now().and_then(Terminal::selected));
        let Some(text) = text.filter(|text| !text.is_empty()) else {
            return Outcome::Taken;
        };

        if clip::copy(&text) {
            Outcome::Say(format!("copied {} chars", text.chars().count()))
        } else {
            Outcome::Taken
        }
    }

    fn tile_mouse(&mut self, event: MouseEvent, at: Position, place: &Place) -> Outcome {
        let Some((number, tile)) = self.tiles.iter().find(|(_, tile)| tile.contains(at)).copied() else {
            return Outcome::Taken;
        };

        let (column, row) = cell(layout::text(tile), event);

        if matches!(event.kind, MouseEventKind::Down(_)) {
            self.go(place, number);
        }

        self.drag = terminals::with(place.dir, |all| {
            let pty = all.at(number)?.pty.as_ref()?;

            on_tile(pty, event, column, row)
        });

        Outcome::Taken
    }
}

/// EVENT for the program if it asked for the mouse; with shift always for the output.
fn on_tile(pty: &Pty, event: MouseEvent, column: u16, row: u16) -> Option<Drag> {
    if !event.modifiers.contains(KeyModifiers::SHIFT) && forward(pty, event, column, row) {
        return matches!(event.kind, MouseEventKind::Down(_)).then_some(Drag::Program);
    }

    on_output(pty, event, column, row)
}

/// EVENT on the output itself: the wheel, or the start of a selection.
fn on_output(pty: &Pty, event: MouseEvent, column: u16, row: u16) -> Option<Drag> {
    match event.kind {
        MouseEventKind::ScrollUp => wheel(pty, WHEEL_LINES),
        MouseEventKind::ScrollDown => wheel(pty, -WHEEL_LINES),
        MouseEventKind::Down(MouseButton::Left) => {
            let mut term = pty.term.lock();

            term.selection = None;
            return Some(Drag::Text(point(term.grid().display_offset(), column, row)));
        }
        _ => {}
    }

    None
}

fn select_to(pty: &Pty, anchor: Point, column: u16, row: u16) {
    let mut term = pty.term.lock();
    let end = point(term.grid().display_offset(), column, row);

    let (from, to) = if end < anchor {
        (Side::Right, Side::Left)
    } else {
        (Side::Left, Side::Right)
    };

    let mut selection = Selection::new(SelectionType::Simple, anchor, from);

    selection.update(end, to);
    term.selection = Some(selection);
}

/// The program asked for the mouse and gets EVENT.
fn forward(pty: &Pty, event: MouseEvent, column: u16, row: u16) -> bool {
    let Some(bytes) = mouse_bytes(event, column, row, pty.mode()) else {
        return false;
    };

    pty.write(bytes);

    true
}

/// The wheel over a program without the mouse: the output, or arrows on a full screen (`less`, `man`).
fn wheel(pty: &Pty, lines: i32) {
    let mode = pty.mode();

    if !mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
        pty.term.lock().scroll_display(Scroll::Delta(lines));
        return;
    }

    let start = if mode.contains(TermMode::APP_CURSOR) {
        "\x1bO"
    } else {
        "\x1b["
    };

    let arrow = if lines > 0 { "A" } else { "B" };

    pty.write(
        format!("{start}{arrow}")
            .repeat(lines.unsigned_abs() as usize)
            .into_bytes(),
    );
}

/// EVENT's cell in TEXT; from outside the nearest one.
fn cell(text: Rect, event: MouseEvent) -> (u16, u16) {
    let column = event.column.clamp(text.x, text.right().max(text.x + 1) - 1);
    let row = event.row.clamp(text.y, text.bottom().max(text.y + 1) - 1);

    (column - text.x, row - text.y)
}

fn point(offset: usize, column: u16, row: u16) -> Point {
    Point::new(Line(i32::from(row) - offset as i32), Column(usize::from(column)))
}
