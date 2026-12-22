//! A small box over a pane: rounded, 1 free cell around it.

use super::theme;
use crate::domain::palette::pal;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::widgets::{Block, BorderType, Clear, Widget};

pub(crate) fn draw_float(buf: &mut Buffer, area: Rect, title: &str) {
    let around = Rect {
        x: area.x.saturating_sub(1),
        y: area.y.saturating_sub(1),
        width: area.width + 2,
        height: area.height + 2,
    }
    .intersection(buf.area);

    Clear.render(around, buf);
    theme::fill(buf, around, pal().base);

    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(theme::accent())
        .title(format!(" {title} "))
        .title_style(theme::accent_bold())
        .render(area.intersection(buf.area), buf);
}

/// What is behind a float: faded, its text only a hint.
pub(crate) fn fade(buf: &mut Buffer, area: Rect) {
    theme::dim(buf, area);
    theme::dim(buf, area);
}
