use crate::ui::theme;
use ratatui::crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::Style,
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

/// An activity row and the box a click on it opens above it.
#[derive(Default)]
pub(super) struct Popup {
    pub open: bool,
    /// The row, as drawn last.
    pub bar: Rect,
    /// The box, as drawn last.
    pub area: Rect,
    pub hover: bool,
}

/// What a mouse event hit.
pub(super) enum Hit {
    Miss,
    /// The row: the box opened or closed.
    Row,
    /// The box, to scroll down by these rows.
    Scroll(isize),
    /// A left click in the box.
    Click,
    /// Any other event over the box: swallowed.
    Inside,
}

impl Popup {
    /// 0 row, 0 box on screen.
    pub(super) fn clear(&mut self) {
        self.bar = Rect::default();
        self.area = Rect::default();
    }

    pub(super) fn mouse(&mut self, event: MouseEvent) -> Hit {
        let at = Position::new(event.column, event.row);
        let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

        self.hover = self.bar.contains(at);

        if click && self.hover {
            self.open = !self.open;
            return Hit::Row;
        }

        if !self.open || !self.area.contains(at) {
            return Hit::Miss;
        }

        match event.kind {
            MouseEventKind::ScrollDown => Hit::Scroll(1),
            MouseEventKind::ScrollUp => Hit::Scroll(-1),
            _ if click => Hit::Click,
            _ => Hit::Inside,
        }
    }

    /// The row with TEXT at the bottom of AREA. The box's place above it, if open and high enough.
    pub(super) fn draw_row(&mut self, frame: &mut Frame, area: Rect, tick: usize, text: &str) -> Option<Rect> {
        self.bar = Rect {
            y: area.bottom() - 1,
            height: 1,
            ..area
        };

        let wave = ["◐", "◓", "◑", "◒"][tick % 4];
        let hint = if self.open { "click: close" } else { "click: details" };

        let style = if self.hover {
            theme::accent().bg(theme::pal().surface1)
        } else {
            theme::accent()
        };

        frame.render_widget(Clear, self.bar);
        frame.render_widget(Paragraph::new(format!("{wave} {text} · {hint}")).style(style), self.bar);

        if !self.open || area.height < 4 {
            return None;
        }

        self.area = Rect {
            height: area.height - 1,
            ..area
        };

        Some(self.area)
    }
}

pub(super) fn draw_frame(frame: &mut Frame, area: Rect, title: &str, hint: &str) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(title, theme::accent_bold()))
        .title_bottom(theme::frame_hints(hint, area.width).right_aligned());
    let inner = block.inner(area);

    frame.render_widget(block, area);
    Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    }
}

pub(super) fn draw_lines(frame: &mut Frame, area: Rect, lines: Vec<Line<'static>>, scroll: &mut usize, style: Style) {
    *scroll = (*scroll).min(lines.len().saturating_sub(usize::from(area.height)));
    frame.render_widget(Paragraph::new(lines).scroll((*scroll as u16, 0)).style(style), area);
}

pub(super) fn truncate(text: String, width: usize) -> String {
    if text.chars().count() > width {
        text.chars().take(width.saturating_sub(1)).collect::<String>() + "…"
    } else {
        text
    }
}

/// SCROLL so that the lines START to END show in POPUP (borders included), as drawn last.
pub(super) fn reveal(scroll: &mut usize, popup: Rect, start: usize, end: usize) {
    let height = usize::from(popup.height.saturating_sub(2));
    if height == 0 {
        return;
    }

    *scroll = (*scroll).max(end.saturating_sub(height)).min(start);
}
