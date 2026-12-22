use super::{App, BRAND, Frame, Line, Paragraph, Rect, Screen, Span, Tab, UnicodeWidthStr, theme};

impl App {
    pub(super) fn draw_header(&mut self, frame: &mut Frame, area: Rect) {
        let mut spans = vec![Span::styled(BRAND, theme::accent_bold()), Span::raw(" ")];
        let mut x = area.x + BRAND.width() as u16 + 1;

        if self.compose.screen == Screen::Pick && self.tab == Tab::Notes {
            spans.push(Span::styled(" new › notes ", theme::pill()));
        } else {
            draw_header_active(self, area, &mut spans, &mut x);
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), area);

        // notifications: kind + agent count (ctrl+n lists them)
        let right = Line::from(crate::features::notifications::badge(
            &crate::domain::notifications::unseen(None),
        ));
        let room = Rect {
            x: x.min(area.right()),
            width: area.right().saturating_sub(x),
            ..area
        };
        let width = room.width.min(right.width() as u16);
        let badge = Rect {
            x: room.right() - width,
            width,
            ..room
        };

        frame.render_widget(Paragraph::new(right), badge);
        self.preview.regions.badge = badge;
        self.draw_code_chips(frame, area, x, badge.x);
    }
}

pub(super) fn draw_header_active(app: &mut App, area: Rect, spans: &mut Vec<Span<'_>>, x: &mut u16) {
    for (tab, label) in [
        (Tab::Code, "code"),
        (Tab::New, "new"),
        (Tab::Merge, "merge"),
        (Tab::Settings, "settings"),
    ] {
        let active = app.cur_tab() == tab;
        let focused = active && app.tabs_focus;

        let style = theme::tab(active, focused);
        let mut label = label.to_string();

        if tab == Tab::New && !app.note_list.selected.is_empty() {
            label = format!("{label} {}", app.note_list.selected.len());
        }

        let width = (label.width() + 2) as u16;

        app.preview.regions.tabs.push((
            Rect {
                x: *x,
                y: area.y,
                width,
                height: 1,
            },
            tab,
        ));
        *x += width + 1;
        spans.push(Span::styled(format!(" {label} "), style));
        spans.push(Span::raw(" "));
    }
}
