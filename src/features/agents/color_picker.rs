//! Color picker of the agent form: every agent color as a swatch in 1 grid, the agent (avatar +
//! name badge) live in the color under the cursor. ←→↑↓: pick · enter / click: take · esc: back.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::domain::agents::{self, PALETTE};
use crate::ui::sprites::{self, Sprite};
use crate::ui::theme;

pub(crate) enum Act {
    None,
    Close,
    Take(usize),
}

pub(crate) struct ColorPick {
    pub(crate) pick: usize,
    per_row: usize,
    /// Swatches on screen (area, color index): the mouse targets.
    cells: Vec<(Rect, usize)>,
}

/// A swatch: 12 columns (10 of color, 2 of gap), 2 rows of color + 1 of name (names: max. 10).
const CELL_W: u16 = 12;
const SWATCH_W: u16 = 10;
const CELL_H: u16 = 4;
const SPRITE_H: u16 = sprites::HEIGHT as u16;

fn rgb(index: usize) -> Color {
    let (red, green, blue) = PALETTE[index].1;

    Color::Rgb(red, green, blue)
}

impl ColorPick {
    pub(crate) fn new(current: usize) -> ColorPick {
        ColorPick {
            pick: current.min(PALETTE.len() - 1),
            per_row: 1,
            cells: vec![],
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Act {
        let count = PALETTE.len();

        match key.code {
            KeyCode::Esc => return Act::Close,
            KeyCode::Enter => return Act::Take(self.pick),
            KeyCode::Left | KeyCode::Char('h') => self.pick = (self.pick + count - 1) % count,
            KeyCode::Right | KeyCode::Char('l') => self.pick = (self.pick + 1) % count,
            KeyCode::Up | KeyCode::Char('k') => self.pick = self.pick.saturating_sub(self.per_row),
            KeyCode::Down | KeyCode::Char('j') => self.pick = (self.pick + self.per_row).min(count - 1),
            _ => {}
        }

        Act::None
    }

    /// A click at AT: on a swatch, that color taken.
    pub(crate) fn click(&mut self, at: Position) -> Act {
        let Some(&(_, index)) = self.cells.iter().find(|(area, _)| area.contains(at)) else {
            return Act::None;
        };

        self.pick = index;

        Act::Take(index)
    }

    /// The picker over AREA: the swatches, agent NAME with SPRITE in the pick.
    pub(crate) fn render(&mut self, frame: &mut Frame<'_>, area: Rect, name: &str, sprite: &Sprite) {
        frame.render_widget(Clear, area);

        let block = Block::new()
            .borders(Borders::ALL)
            .border_style(theme::accent())
            .title(Span::styled(" color ", theme::accent_bold()))
            .style(theme::text());
        let inner = block.inner(area);

        frame.render_widget(block, area);
        self.cells.clear();

        if inner.height < SPRITE_H + CELL_H + 3 || inner.width < CELL_W {
            return;
        }

        self.render_head(frame, inner, name, sprite);

        let grid = Rect {
            y: inner.y + SPRITE_H + 1,
            height: inner.height.saturating_sub(SPRITE_H + 2),
            ..inner
        };

        self.per_row = usize::from(((grid.width + CELL_W - SWATCH_W) / CELL_W).max(1));

        // the swatches until the grid is full
        let _shown = (0..PALETTE.len())
            .take_while(|&index| self.render_cell(frame, grid, index))
            .count();

        let keys = "←→↑↓ pick · enter / click take · esc back";
        let foot = Rect {
            y: inner.bottom() - 1,
            height: 1,
            ..inner
        };

        frame.render_widget(Paragraph::new(Line::styled(keys, theme::muted())), foot);
    }

    /// The agent in the pick: avatar, name badge, the color's name + hex.
    fn render_head(&self, frame: &mut Frame<'_>, inner: Rect, name: &str, sprite: &Sprite) {
        let (color_name, (red, green, blue)) = PALETTE[self.pick];
        let color = rgb(self.pick);
        let name = if name.is_empty() { "agent" } else { name };
        let badge = Style::default()
            .bg(color)
            .fg(theme::pal().on_accent)
            .add_modifier(Modifier::BOLD);
        let hex = format!(
            "  #{red:02X}{green:02X}{blue:02X} · {}/{}",
            self.pick + 1,
            PALETTE.len()
        );
        let side = vec![
            vec![
                Span::raw("   "),
                Span::styled(format!(" {name} "), badge),
                Span::styled("  @", theme::muted()),
                Span::styled(name.to_string(), Style::default().fg(color)),
            ],
            vec![],
            vec![
                Span::styled(
                    format!("   {color_name}"),
                    Style::default().fg(color).add_modifier(Modifier::BOLD),
                ),
                Span::styled(hex, theme::muted()),
            ],
        ];
        let head = Rect {
            height: SPRITE_H,
            ..inner
        };

        frame.render_widget(Paragraph::new(sprites::lines(sprite, color, side)), head);
    }

    /// Swatch INDEX in GRID. False: 0 room left.
    fn render_cell(&mut self, frame: &mut Frame<'_>, grid: Rect, index: usize) -> bool {
        let column = u16::try_from(index % self.per_row).unwrap_or(0);
        let row = u16::try_from(index / self.per_row).unwrap_or(u16::MAX);
        let (left, top) = (
            grid.x + column * CELL_W,
            grid.y.saturating_add(row.saturating_mul(CELL_H)),
        );

        if top + CELL_H > grid.bottom() + 1 {
            return false;
        }

        let swatch = Style::default().bg(rgb(index));
        let fill = Rect {
            x: left,
            y: top,
            width: SWATCH_W,
            height: 2,
        };

        frame.render_widget(Paragraph::new("").style(swatch), fill);

        // the pick: its label line in its color, dark text, as wide as the swatch
        let name = PALETTE[index].0;
        let width = usize::from(SWATCH_W);

        let label = if index == self.pick {
            let state = swatch.fg(theme::pal().on_accent).add_modifier(Modifier::BOLD);

            Line::styled(format!("{name:<width$}"), state)
        } else {
            Line::styled(name.to_string(), theme::muted())
        };

        let label_area = Rect {
            x: left,
            y: top + 2,
            width: SWATCH_W.min(grid.right().saturating_sub(left)),
            height: 1,
        };

        frame.render_widget(Paragraph::new(label), label_area);
        self.cells.push((
            Rect {
                x: left,
                y: top,
                width: SWATCH_W,
                height: 3,
            },
            index,
        ));

        true
    }
}

/// The color row of the form: a swatch, the name (INDEX: color index), the keys.
pub(crate) fn row(index: usize, on: bool) -> Line<'static> {
    let color = agents::color(Some(agents::COLORS[index]));
    let state = theme::bold().bg(if on { theme::pal().surface0 } else { Color::Reset });
    let hint = Style::default().fg(if on {
        theme::pal().subtext0
    } else {
        theme::pal().overlay0
    });

    Line::from(vec![
        Span::styled(if on { "‹" } else { " " }, theme::accent()),
        Span::raw(" "),
        Span::styled("    ", Style::default().bg(color)),
        Span::styled(format!(" {} ", agents::COLORS[index]), state.fg(color)),
        Span::styled(if on { "›" } else { " " }, theme::accent()),
        Span::styled(format!("  {} colors: enter · ←→ cycle", agents::COLORS.len()), hint),
    ])
}
