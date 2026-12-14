use super::{Block, BorderType, Borders, Clear, Frame, Line, Menu, Paragraph, Rect, Span, theme};

const HINTS: [(&str, &str); 3] = [("↑↓", "move"), ("enter", "run"), ("esc", "close")];

impl Menu {
    /// The modal in AREA (the whole screen), as a command palette: centered on the screen's
    /// width, its top on the row below the header row (row 0).
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect) {
        // wide screens: up to 100 columns (45% of the width), 76 at least
        let width = area.width.saturating_sub(4).min((area.width * 45 / 100).clamp(76, 100));
        let top = area.y + 1.min(area.height.saturating_sub(8));
        let height = area.bottom().saturating_sub(top + 1).min(32).max(8.min(area.height));
        let bounds = Rect {
            x: area.x + (area.width - width) / 2,
            y: top,
            width,
            height,
        };

        self.layout.frame = bounds;

        // a modal: the screen behind it fades
        theme::dim(frame.buffer_mut(), area);
        frame.render_widget(Clear, bounds);
        let block = Block::new()
            .borders(Borders::ALL)
            .border_type(BorderType::Plain)
            .border_style(theme::accent())
            .title(Span::styled(" quick ", theme::accent_bold()))
            .style(theme::text());
        let inner = block.inner(bounds);

        frame.render_widget(block, bounds);
        let inner = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };
        if inner.height < 3 {
            return;
        }

        let body = Rect {
            height: inner.height - 2,
            ..inner
        };
        let foot = Rect {
            y: inner.bottom() - 1,
            height: 1,
            ..inner
        };

        self.layout.rows.clear();
        self.draw_quick(frame, body);

        let mut spans = Vec::new();

        for (key, label) in HINTS {
            spans.push(Span::styled(format!("{key} "), theme::accent()));
            spans.push(Span::styled(format!("{label}   "), theme::muted()));
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), foot);
    }
}
