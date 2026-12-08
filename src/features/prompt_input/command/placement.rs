//! Where the dropdowns of the open levels go. Each level beside its parent (0 room beside: above
//! the open ones). A screen too small for every level without overlap: the outer levels give way,
//! the open level takes the place of the 1st one (its label names the path).

use super::render::MenuView;
use super::{COMMANDS, Command, Position, Rect, SECTIONS, dropdown};

/// Most lines of the 1st level in view: every command and section label (the 1st on the border).
const MAX_LINES: usize = COMMANDS.len() + SECTIONS.len() - 1;

#[derive(Clone, Copy)]
pub(super) struct CommandLayout {
    pub(super) room: Rect,
    pub(super) anchor: Rect,
    pub(super) up: bool,
    /// The dropdown drawn last and the y of its current row: the next level goes beside it.
    pub(super) parent: Option<(Rect, u16)>,
    /// The area of the dropdowns drawn so far.
    pub(super) stack: Option<Rect>,
}

impl CommandLayout {
    pub(super) fn new(bounds: Rect, avoid: Rect, at: Position) -> Self {
        // below the `>`, else above the box: room for a full list (12 rows)
        let (up, room, anchor) = dropdown::beside(bounds, avoid, at, 12);

        Self {
            room,
            anchor,
            up,
            parent: None,
            stack: None,
        }
    }

    pub(super) fn add(&mut self, placed: &Placed) {
        self.stack = Some(self.stack.map_or(placed.area, |stack| stack.union(placed.area)));
        self.parent = Some((placed.area, placed.current_y));
    }
}

/// A dropdown's place: its area, its 1st line in view, the y of its current row.
pub(super) struct Placed {
    pub(super) area: Rect,
    pub(super) offset: usize,
    pub(super) current_y: u16,
}

/// The place of VIEW's dropdown after the ones in LAYOUT. None: 0 room for 1 row.
pub(super) fn place_menu(command: &Command, view: &MenuView<'_>, layout: &CommandLayout) -> Option<Placed> {
    let rows = view.total().max(1);
    let width = view.width as u16;

    let area = match (layout.parent, layout.stack) {
        (Some((parent, y)), Some(stack)) => dropdown::place_beside(parent, y, width, rows, layout.room, stack),
        // the 1st level: every command and section label in view (room allowing)
        _ if view.lines.is_some() => dropdown::place_max(layout.anchor, width, rows, MAX_LINES, layout.room, layout.up),
        _ => dropdown::place(layout.anchor, width, rows, layout.room, layout.up),
    }?;

    let shown = (area.height as usize).saturating_sub(2);
    let last = command.offset[view.depth];

    let (offset, line) = match &view.lines {
        Some(lines) => (
            dropdown::fit_sectioned(last, view.cursor, lines, shown),
            lines
                .iter()
                .position(|line| *line == dropdown::Entry::Row(view.cursor))
                .unwrap_or(0),
        ),
        None => (dropdown::fit(last, view.cursor, view.len, shown), view.cursor),
    };

    // the current row out of view: the parent's 1st row lines up the next level
    let in_view = (offset..offset + shown).contains(&line);
    let current_y = area.y + 1 + if in_view { (line - offset) as u16 } else { 0 };

    Some(Placed {
        area,
        offset,
        current_y,
    })
}

/// The 1st of VIEWS (the open levels, the outermost 1st) to draw: the outermost from which each
/// dropdown finds a place beside or above the ones before it, 0 overlap. Else the open level only.
pub(super) fn first_shown(command: &Command, views: &[MenuView<'_>], layout: CommandLayout) -> usize {
    let open = views.len().saturating_sub(1);

    (0..open)
        .find(|&first| fits(command, &views[first..], layout))
        .unwrap_or(open)
}

fn fits(command: &Command, views: &[MenuView<'_>], mut layout: CommandLayout) -> bool {
    let mut areas: Vec<Rect> = Vec::new();

    for view in views {
        let Some(placed) = place_menu(command, view, &layout) else {
            return false;
        };

        if areas.iter().any(|area| area.intersects(placed.area)) {
            return false;
        }

        areas.push(placed.area);
        layout.add(&placed);
    }

    true
}
