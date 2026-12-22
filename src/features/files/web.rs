//! The web pages of the list (artifacts): the card right of it, their words.

use super::{Act, Entry, Frame, Line, Paragraph, Rect, Source, Span, View, theme};
use crate::domain::artifacts::Page;
use ratatui::widgets::Wrap;

impl Entry {
    /// The web page of this row (None: a file).
    pub(super) fn page(&self) -> Option<&Page> {
        match &self.source {
            Source::Web(page) => Some(page),
            _ => None,
        }
    }

    /// `e`: a page in the browser, a file in the IDE.
    pub(super) fn open(&self) -> Act {
        self.page()
            .map_or_else(|| Act::Open(self.path.clone()), |page| Act::Browse(page.url.clone()))
    }
}

/// PAGE's name in the list: its title, else its link.
pub(super) fn label(page: &Page) -> String {
    if page.title.is_empty() {
        page.url.trim_start_matches("https://").to_string()
    } else {
        page.title.clone()
    }
}

impl View {
    /// The card of PAGE in PREVIEW: 0 fetch (a new Claude page is private: a login screen).
    pub(super) fn draw_page(&mut self, frame: &mut Frame, preview: Rect, page: &Page) {
        self.image_cache.image_want = None;
        self.image_cache.image_kick = false;

        let verb = if page.made {
            "published"
        } else {
            "linked, not published here"
        };

        let fact = |name: &str, value: String| {
            Line::from(vec![
                Span::styled(format!("{name:<8}"), theme::muted()),
                Span::styled(value, theme::text()),
            ])
        };

        let mut lines = vec![
            Line::styled(label(page), theme::bold()),
            Line::styled(page.url.clone(), theme::fg(theme::pal().info())),
            Line::default(),
            fact("from", page.agent.clone()),
            fact("last", format!("{} · {verb}", super::draw::age(page.at))),
        ];

        if !page.readers.is_empty() {
            lines.push(fact("access", format!("{} (at that time)", page.readers)));
        }

        let area = Rect {
            x: preview.x + 1,
            width: preview.width.saturating_sub(1),
            ..preview
        };

        frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), area);
        self.draw_text_select(frame.buffer_mut(), area, std::path::Path::new(&page.url), &[]);
    }
}
