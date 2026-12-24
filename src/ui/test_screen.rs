//! What a test drew, as text.

use ratatui::{Frame, Terminal, backend::TestBackend, buffer::Buffer};

/// DRAW on a screen of WIDTH x HEIGHT: its rows.
pub(crate) fn drawn(width: u16, height: u16, draw: impl FnOnce(&mut Frame)) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(draw).unwrap();
    rows(terminal.backend().buffer())
}

pub(crate) fn rows(buffer: &Buffer) -> Vec<String> {
    buffer
        .content
        .chunks(usize::from(buffer.area.width).max(1))
        .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
        .collect()
}
