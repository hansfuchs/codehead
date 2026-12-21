use super::stream::StreamFrame;
use super::{Frame, Line, Paragraph, Rect, View, chat, drawn_cols, theme};
impl View {
    pub(super) fn draw_stream_waves(&self, frame: &mut Frame, window: &StreamFrame) {
        draw_waves(self, frame, window);
    }
    /// The times that run: the rows are drawn once, their times each second.
    pub(super) fn draw_stream_clocks(&self, frame: &mut Frame, window: &StreamFrame) {
        let now = crate::engine::now_ms();

        let seen = window.start + window.cut..window.end;
        let running = |clock: &chat::Clock| match self.thread.items.get(clock.item)? {
            _ if !seen.contains(&clock.row) => None,
            chat::Item::Run(run) => Some((*clock, run.millis(now))),
            chat::Item::House(house) => Some((*clock, now.saturating_sub(house.started))),
            _ => None,
        };

        for (clock, millis) in self.stream.drawn.clocks.iter().filter_map(running) {
            let y = window.shown.y + (clock.row - window.start - window.cut) as u16;
            let area = Rect {
                x: window.area.x + clock.end.saturating_sub(chat::TIME) as u16,
                y,
                width: chat::TIME as u16,
                height: 1,
            };
            let time = Line::styled(chat::clock_text(millis), theme::muted());

            frame.render_widget(Paragraph::new(time.right_aligned()), area.intersection(window.shown));
        }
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
        let target = self.stream.drawn.hits.contains_key(&row_index);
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
        } else if target && drawn_cols(&row.line).contains(&col) {
            hover_row(self, buf, area, (at.y, row_index));
        }
    }

    /// The screen row of the sections' cursor.
    pub(super) fn cursor_rect(&self) -> Option<Rect> {
        let row = self.cursor_row()?;
        let area = self.layout.stream_rect;
        let y = (area.y..area.bottom()).find(|&y| self.row_at(y) == Some(row))?;

        Some(Rect { y, height: 1, ..area })
    }

    pub(super) fn draw_stream_cursor(&self, frame: &mut Frame) {
        let at = self.cursor_row().zip(self.cursor_rect());

        if let Some((row, rect)) = at.filter(|_| self.region() == super::Region::Sections) {
            hover_row(self, frame.buffer_mut(), rect, (rect.y, row));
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

fn hover_row(view: &View, buf: &mut ratatui::buffer::Buffer, area: Rect, (y, drawn_row): (u16, usize)) {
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
