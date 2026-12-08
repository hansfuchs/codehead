use super::stream::StreamFrame;
use super::{Frame, Line, Paragraph, Rect, View, chat, theme};
impl View {
    pub(super) fn draw_stream_waves(&self, frame: &mut Frame, window: &StreamFrame) {
        draw_waves(self, frame, window);
    }
    pub(super) fn draw_stream_hover(&self, frame: &mut Frame, window: &StreamFrame) {
        let Some(at) = self.selection.hover.filter(|point| window.shown.contains(*point)) else {
            return;
        };

        let Some(row_index) = self.row_at(at.y) else {
            return;
        };

        let area = window.area;
        let buf = frame.buffer_mut();

        let col = at.x - area.x;
        let row = &self.stream.drawn.rows[row_index];
        let section = self.stream.drawn.section(row_index);
        let span = row
            .links
            .iter()
            .chain(row.copies.iter())
            .find(|(start, end, _)| col >= *start && col < *end)
            .map(|(start, end, _)| (*start, *end));

        if let Some((start, end)) = span {
            theme::hover(
                buf,
                Rect {
                    x: area.x + start,
                    y: at.y,
                    width: end - start,
                    height: 1,
                },
            );
        } else if let Some(rows) = section {
            hover_section(self, buf, window, rows);
        }
    }

    pub(super) fn draw_stream_fold(&self, frame: &mut Frame, area: Rect) {
        let buf = frame.buffer_mut();

        if self.stream.back == 0 || area.height <= 1 {
            return;
        }

        let y = area.bottom() - 1;

        for x in area.x..area.right() {
            buf[(x, y)].reset();
            buf[(x, y)].set_symbol("┄").set_style(theme::line());
        }
    }
    pub(super) fn draw_stream_empty(&self, frame: &mut Frame, window: &StreamFrame) {
        if window.total != 0 {
            return;
        }

        let area = window.area;

        let note = if self.agents.members.is_empty() {
            "0 agents on this thread · @name brings one in"
        } else {
            "waiting for the first event…"
        };

        frame.render_widget(
            Paragraph::new(Line::styled(format!("  {note}"), theme::muted())),
            Rect {
                y: area.bottom().saturating_sub(1),
                height: 1,
                ..area
            },
        );
    }
}

/// The hover on every row of the section (first, last) on screen: the rows of the window, minus
/// the rows cut on top.
fn hover_section(view: &View, buf: &mut ratatui::buffer::Buffer, window: &StreamFrame, (first, last): (usize, usize)) {
    let top = window.start + window.cut;
    let last = last.min(window.end.saturating_sub(1));

    for drawn_row in first.max(top)..=last {
        let y = window.shown.y + (drawn_row - top) as u16;

        if y < window.shown.bottom() {
            hover_message(view, buf, window.area, (y, drawn_row));
        }
    }
}

fn hover_message(view: &View, buf: &mut ratatui::buffer::Buffer, area: Rect, (y, drawn_row): (u16, usize)) {
    let (x0, x1) = if view.stream.look == chat::Look::Bubbles {
        let line = view.stream.drawn.rows.get(drawn_row).map(|row| &row.line);
        let (left, right) = line.and_then(box_columns).unwrap_or((0, usize::from(area.width)));

        // bubbles: the hover stays inside the box's 2 columns of padding
        (
            area.x + left as u16 + 2,
            (area.x + right as u16).saturating_sub(2).min(area.right()),
        )
    } else {
        (area.x, area.right())
    };

    theme::hover(
        buf,
        Rect {
            x: x0,
            y,
            width: x1.saturating_sub(x0),
            height: 1,
        },
    );
}

/// The columns (left end, right end) of the box LINE is a row of: the blank pad before its bg,
/// its width up to its bg's end. A row outside a box: none.
fn box_columns(line: &Line) -> Option<(usize, usize)> {
    let closed = line.spans.last().is_some_and(|span| span.style.bg.is_some());
    let pad: usize = line
        .spans
        .iter()
        .take_while(|span| span.content.trim().is_empty() && span.style.bg.is_none())
        .map(|span| crate::ui::padding::width(&Line::from(span.clone())))
        .sum();

    closed.then(|| (pad, crate::ui::padding::width(line)))
}

fn draw_waves(view: &View, frame: &mut Frame, window: &StreamFrame) {
    let tick = view.tick();
    let StreamFrame {
        area,
        shown,
        start,
        end,
        cut,
        ..
    } = *window;

    let now = crate::engine::now_ms();

    for wave in &view.stream.drawn.waves {
        if wave.row < start + cut || wave.row >= end {
            continue;
        }

        let y = shown.y + (wave.row - start - cut) as u16;

        // + 1: the border's gap column right of the room (the bar's rule ends there)
        if y < shown.bottom() && area.x + wave.col + wave.room < area.right() {
            frame.render_widget(
                Paragraph::new(chat::progress_bar(&view.thread, wave, tick, now)),
                Rect {
                    x: area.x + wave.col,
                    y,
                    width: wave.room + 1,
                    height: 1,
                },
            );
        }
    }
}
