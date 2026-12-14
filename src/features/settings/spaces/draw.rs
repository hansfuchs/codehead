//! The spaces on the screen: the page, the form or the `+ new space` page, the rail's last word on
//! a delete in the last rows (where the page puts its own).

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::SpacesTab;
use super::lines::color;
use crate::ui::theme;

const INTRO: [&str; 4] = [
    "Every agent reaches every repo, 1 login per harness.",
    "",
    "A space keeps folders, GitHub and subscriptions apart:",
    "work, personal. Each thread runs in 1 space.",
];

impl SpacesTab {
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        if let Some(form) = self.form.as_mut() {
            form.draw(frame, area, active);
        } else if let Some(page) = self.page.as_mut() {
            let head = Line::from(vec![
                Span::styled("▪ ", theme::fg(color(&page.space.color))),
                Span::styled(page.space.name.clone(), theme::accent_bold()),
            ]);
            let rows = Rect {
                y: area.y + 2,
                height: area.height.saturating_sub(2),
                ..area
            };

            frame.render_widget(Paragraph::new(head), Rect { height: 1, ..area });
            page.draw(frame, rows, active);
        } else {
            frame.render_widget(Paragraph::new(self.intro()), area);
        }

        self.draw_note(frame, area);
    }

    /// The rail's note in the last rows of AREA, over the page's own.
    fn draw_note(&self, frame: &mut Frame, area: Rect) {
        let note = self.note_lines();
        let height = (note.len() as u16).min(area.height);
        if height == 0 {
            return;
        }

        let rows = Rect {
            y: area.bottom() - height,
            height,
            ..area
        };

        // blanks, not `Clear`: the rows keep the pane's background
        for position in rows.positions() {
            frame.buffer_mut()[position].set_symbol(" ");
        }

        frame.render_widget(Paragraph::new(note), rows);
    }

    /// The rail's note: a refusal in the error color, its threads below it.
    fn note_lines(&self) -> Vec<Line<'static>> {
        self.rail_note
            .iter()
            .enumerate()
            .map(|(i, text)| note_line(i, text))
            .collect()
    }

    /// The `+ new space` page: why a space, the key that makes one (the load error, if any).
    fn intro(&self) -> Vec<Line<'static>> {
        let head = if self.spaces.is_empty() {
            "0 spaces"
        } else {
            "new space"
        };

        let mut lines = vec![Line::styled(head, theme::accent_bold()), Line::from("")];

        lines.extend(INTRO.iter().map(|text| Line::styled(*text, theme::text())));
        lines.push(Line::from(""));
        lines.push(Line::styled("enter: new space", theme::muted()));

        if !self.error.is_empty() {
            lines.push(Line::from(""));
            lines.push(Line::styled(
                format!("✕ {}", self.error),
                theme::fg(theme::pal().error()),
            ));
        }

        lines
    }
}

/// Line I of the rail's note: the 1st in the error color for a refusal, the rest muted below it.
fn note_line(i: usize, text: &str) -> Line<'static> {
    if i > 0 {
        return Line::styled(format!("  {text}"), theme::muted());
    }

    let style = if text.starts_with('✕') {
        theme::fg(theme::pal().error())
    } else {
        theme::text()
    };

    Line::styled(text.to_string(), style)
}
