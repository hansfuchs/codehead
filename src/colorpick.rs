//! Color picker of the agent form: every agent color as a swatch in 1 grid, the agent (avatar +
//! name badge) live in the color under the cursor. ←→↑↓: pick · enter / click: take · esc: back.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::layout::{Position, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Paragraph};

use crate::agents::{self, PALETTE};
use crate::sprites::{self, Sprite};
use crate::theme;

pub enum Act {
    None,
    Close,
    Take(usize),
}

pub struct ColorPick {
    pub pick: usize,
    per_row: usize,
    /// Swatches on screen (area, color index): the mouse targets.
    cells: Vec<(Rect, usize)>,
}

/// A swatch: 12 columns (10 of color, 2 of gap), 2 rows of color + 1 of name (names: max. 10).
const CELL_W: u16 = 12;
const SWATCH_W: u16 = 10;
const CELL_H: u16 = 4;

impl ColorPick {
    pub fn new(current: usize) -> ColorPick {
        ColorPick { pick: current.min(PALETTE.len() - 1), per_row: 1, cells: vec![] }
    }

    pub fn key(&mut self, k: KeyEvent) -> Act {
        let n = PALETTE.len();
        match k.code {
            KeyCode::Esc => return Act::Close,
            KeyCode::Enter => return Act::Take(self.pick),
            KeyCode::Left | KeyCode::Char('h') => self.pick = (self.pick + n - 1) % n,
            KeyCode::Right | KeyCode::Char('l') => self.pick = (self.pick + 1) % n,
            KeyCode::Up | KeyCode::Char('k') => self.pick = self.pick.saturating_sub(self.per_row),
            KeyCode::Down | KeyCode::Char('j') => self.pick = (self.pick + self.per_row).min(n - 1),
            _ => {}
        }
        Act::None
    }

    /// A click at AT: on a swatch, that color taken.
    pub fn click(&mut self, at: Position) -> Act {
        match self.cells.iter().find(|(r, _)| r.contains(at)) {
            Some(&(_, i)) => {
                self.pick = i;
                Act::Take(i)
            }
            None => Act::None,
        }
    }

    /// The picker over AREA: the swatches, agent NAME with SPRITE in the pick.
    pub fn render(&mut self, f: &mut Frame, area: Rect, name: &str, sprite: &Sprite) {
        f.render_widget(Clear, area);
        let block = Block::new().borders(Borders::ALL).border_style(theme::accent()).title(Span::styled(" color ", theme::accent_bold())).style(theme::text());
        let inner = block.inner(area);
        f.render_widget(block, area);
        self.cells.clear();
        if inner.height < sprites::H as u16 + CELL_H + 3 || inner.width < CELL_W {
            return;
        }
        // the agent in the pick: avatar, name badge, the color's name + hex
        let (cname, (r, g, b)) = PALETTE[self.pick];
        let c = Color::Rgb(r, g, b);
        let name = if name.is_empty() { "agent" } else { name };
        let side = vec![
            vec![Span::raw("   "), Span::styled(format!(" {name} "), Style::default().bg(c).fg(theme::pal().on_accent).add_modifier(Modifier::BOLD)), Span::styled("  @", theme::muted()), Span::styled(name.to_string(), Style::default().fg(c))],
            vec![],
            vec![Span::styled(format!("   {cname}"), Style::default().fg(c).add_modifier(Modifier::BOLD)), Span::styled(format!("  #{r:02X}{g:02X}{b:02X} · {}/{}", self.pick + 1, PALETTE.len()), theme::muted())],
        ];
        f.render_widget(Paragraph::new(sprites::lines(sprite, c, side)), Rect { height: sprites::H as u16, ..inner });
        // the grid: every color at once
        let grid = Rect { y: inner.y + sprites::H as u16 + 1, height: inner.height.saturating_sub(sprites::H as u16 + 2), ..inner };
        self.per_row = ((grid.width + CELL_W - SWATCH_W) / CELL_W).max(1) as usize;
        for (i, (n, (r, g, b))) in PALETTE.iter().enumerate() {
            let (col, row) = ((i % self.per_row) as u16, (i / self.per_row) as u16);
            let (x, y) = (grid.x + col * CELL_W, grid.y + row * CELL_H);
            if y + CELL_H > grid.bottom() + 1 {
                break;
            }
            let c = Color::Rgb(*r, *g, *b);
            let sel = i == self.pick;
            let sw = Style::default().bg(c);
            f.render_widget(Paragraph::new("").style(sw), Rect { x, y, width: SWATCH_W, height: 2 });
            // the pick: its label line in its color, dark text, as wide as the swatch
            let w = SWATCH_W as usize;
            let label = if sel { Line::styled(format!("{n:<w$}"), sw.fg(theme::pal().on_accent).add_modifier(Modifier::BOLD)) } else { Line::styled(n.to_string(), theme::muted()) };
            f.render_widget(Paragraph::new(label), Rect { x, y: y + 2, width: SWATCH_W.min(grid.right().saturating_sub(x)), height: 1 });
            self.cells.push((Rect { x, y, width: SWATCH_W, height: 3 }, i));
        }
        let keys = "←→↑↓ pick · enter / click take · esc back";
        f.render_widget(Paragraph::new(Line::styled(keys, theme::muted())), Rect { y: inner.bottom() - 1, height: 1, ..inner });
    }
}

/// The color row of the form: a swatch, the name (C: color index), the keys.
pub fn row(c: usize, on: bool) -> Line<'static> {
    let col = agents::color(Some(agents::COLORS[c]));
    let st = if on { theme::bold().bg(theme::pal().surface0) } else { theme::bold() };
    Line::from(vec![
        Span::styled(if on { "‹" } else { " " }, theme::accent()),
        Span::raw(" "),
        Span::styled("    ", Style::default().bg(col)),
        Span::styled(format!(" {} ", agents::COLORS[c]), st.fg(col)),
        Span::styled(if on { "›" } else { " " }, theme::accent()),
        Span::styled(format!("  {} colors: enter · ←→ cycle", agents::COLORS.len()), if on { theme::muted() } else { Style::default().fg(theme::pal().overlay0) }),
    ])
}
