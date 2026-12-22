//! The code tab's menu as it is drawn.

use super::menu::{CodeMenu, Hit, Item};
use super::{CodePanes, Keys};
use crate::domain::terminals;
use crate::features::terminals::{Act, Listed, Place, has_column};
use crate::ui::float::{draw_float, fade};
use crate::ui::theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use unicode_width::UnicodeWidthStr;

const WIDTH: u16 = 46;
/// Left and right of a row's text: the border, the key, the bracket, 1 free column.
const AROUND: u16 = 7;

pub(super) struct Row {
    key: String,
    bracket: &'static str,
    /// The bracket of the group on the screen.
    near: bool,
    label: String,
    end: String,
    end_style: Style,
}

impl Row {
    pub(super) fn new(key: &str, label: String) -> Self {
        Self {
            key: key.to_string(),
            bracket: " ",
            near: false,
            label,
            end: String::new(),
            end_style: theme::muted(),
        }
    }

    pub(super) fn end(self, end: String) -> Self {
        Self { end, ..self }
    }

    pub(super) fn terminal(listed: Listed) -> Self {
        Self {
            key: listed.number.to_string(),
            bracket: listed.bracket,
            near: listed.near,
            label: listed.name,
            end: listed.state,
            end_style: listed.style,
        }
    }

    /// What runs or failed in PLACE's terminals at the end.
    pub(super) fn state(self, place: &Place) -> Self {
        if place.pending {
            return self;
        }

        let (running, missed) = terminals::with(place.dir, |all| (all.running(), all.missed()));

        match (missed, running) {
            (Some((_, failed)), _) => Self {
                end: format!("✕ {failed} failed"),
                end_style: theme::fg(theme::pal().error()),
                ..self
            },
            (None, 0) => self,
            (None, running) => self.end(format!("{running} running")),
        }
    }
}

/// The menu's lines: a row, the row of actions, a line between 2 parts.
enum Line {
    Row(Item, Row),
    Actions,
    Rule,
}

fn lines(rows: Vec<(Item, Row)>) -> Vec<Line> {
    let some = rows.iter().any(|(item, _)| *item == Item::Draft);
    let mut lines = Vec::new();

    for (item, row) in rows {
        match item {
            Item::Draft => lines.push(Line::Actions),
            Item::All => lines.push(Line::Rule),
            _ => {}
        }

        let rule = some && item == Item::Terminals;

        lines.push(Line::Row(item, row));
        lines.extend(rule.then_some(Line::Rule));
    }

    lines
}

impl CodePanes {
    /// What floats over the drawn code tab: the end question, the menu.
    pub(crate) fn draw_over(&mut self, buf: &mut Buffer, keys: Keys, place: &Place) {
        self.terminals.draw_floats(buf, place);

        if self.menu.is_none() {
            return;
        }

        let edge = self.column_edge();
        let width = WIDTH.min((edge - self.body.x).saturating_sub(3));
        let lines = lines(self.rows(keys, usize::from(width.saturating_sub(AROUND)), place));
        let area = self.menu_area(edge, width, lines.len() as u16 + 2);
        let actions = self.actions(place);

        // the panes the menu is about stay bright
        fade(
            buf,
            Rect {
                width: edge - self.body.x,
                ..self.body
            },
        );

        if let Some(menu) = &mut self.menu {
            draw_menu(buf, area, menu, &lines, &actions);
        }
    }

    /// The row of actions: (its key, its word, what it does, it has no room now).
    fn actions(&self, place: &Place) -> Vec<(&'static str, &'static str, Act, bool)> {
        let full = !place.pending && terminals::with(place.dir, |all| !self.terminals.has_room(all));

        let other = if self.terminals.shape().bottom {
            "put right"
        } else {
            "put below"
        };

        let mut actions = vec![
            ("+", "new", Act::New, false),
            ("/", "tile", Act::Tile, full),
            ("x", "end", Act::End, false),
        ];

        if has_column(self.body.width) {
            actions.push(("p", other, Act::Move, false));
        }

        actions
    }

    /// The left edge of the column at the right, else the end of the screen.
    fn column_edge(&self) -> u16 {
        [self.layout.chat, self.layout.panel]
            .iter()
            .filter(|pane| !pane.is_empty() && pane.x > self.body.x)
            .map(|pane| pane.x)
            .min()
            .unwrap_or_else(|| self.body.right())
    }

    fn menu_area(&self, edge: u16, width: u16, height: u16) -> Rect {
        let panel = self.layout.panel;
        let at_top = panel.is_empty() || edge < self.body.right();

        let y = if at_top {
            self.body.y + 1
        } else {
            panel.y.saturating_sub(height + 1).max(self.body.y + 1)
        };

        Rect::new(edge.saturating_sub(width + 3), y, width, height).intersection(self.body)
    }
}

fn draw_menu(
    buf: &mut Buffer,
    area: Rect,
    menu: &mut CodeMenu,
    lines: &[Line],
    actions: &[(&'static str, &'static str, Act, bool)],
) {
    draw_float(buf, area, "code tab");
    menu.area = area;
    menu.hits.clear();

    for (y, line) in (area.y + 1..area.bottom().saturating_sub(1)).zip(lines) {
        let place = Rect {
            x: area.x + 1,
            y,
            width: area.width.saturating_sub(2),
            height: 1,
        };

        match line {
            Line::Rule => {
                let width = usize::from(place.width.saturating_sub(2));

                buf.set_string(place.x + 1, y, "─".repeat(width), theme::line());
            }
            Line::Actions => draw_actions(buf, place, menu, actions),
            Line::Row(item, row) => {
                draw_row(buf, place, row, *item == menu.at);
                menu.hits.push((place, Hit::Row(*item)));
            }
        }
    }
}

fn draw_actions(
    buf: &mut Buffer,
    line: Rect,
    menu: &mut CodeMenu,
    actions: &[(&'static str, &'static str, Act, bool)],
) {
    let mut x = line.x + 1;

    for (key, word, act, full) in actions {
        let dark = theme::fg(theme::pal().overlay0);

        let [key_style, style] = if *full {
            [dark, dark]
        } else {
            [theme::accent_bold(), theme::text()]
        };

        let room = usize::from(line.right().saturating_sub(x));
        let (end, _) = buf.set_stringn(x, line.y, format!("{key}  "), room, key_style);
        let room = usize::from(line.right().saturating_sub(end));
        let (end, _) = buf.set_stringn(end, line.y, word, room, style);

        menu.hits.push((Rect::new(x, line.y, end - x, 1), Hit::Do(*act)));
        x = (end + 3).min(line.right());
    }
}

fn draw_row(buf: &mut Buffer, line: Rect, row: &Row, picked: bool) {
    let colors = theme::pal();
    let color = |normal: Style| if picked { theme::fg(colors.on_accent) } else { normal };
    let bold = if picked { Modifier::BOLD } else { Modifier::empty() };

    let bracket = if row.near {
        theme::accent()
    } else {
        theme::fg(colors.overlay0)
    };

    let end_width = row.end.width() as u16;
    let room = usize::from(line.width.saturating_sub(6 + end_width));
    let label = color(theme::text()).add_modifier(bold);

    // 1 column at a time: a narrow screen has room for less
    buf.set_stringn(line.x, line.y, " ", usize::from(line.width), label);
    buf.set_stringn(
        line.x + 1,
        line.y,
        &row.key,
        usize::from(line.width.saturating_sub(1)),
        color(theme::accent_bold()),
    );
    buf.set_stringn(
        line.x + 2,
        line.y,
        row.bracket,
        usize::from(line.width.saturating_sub(2)),
        color(bracket),
    );
    buf.set_stringn(line.x + 4, line.y, &row.label, room, label);

    if end_width + 1 < line.width {
        buf.set_string(line.right() - end_width - 1, line.y, &row.end, color(row.end_style));
    }

    if picked {
        theme::fill_over(buf, line, colors.accent);
    }
}
