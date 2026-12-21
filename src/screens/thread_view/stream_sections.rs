use super::stream::StreamFrame;
use super::{Clear, Frame, HashMap, Paragraph, Rect, StreamState, View, chat};
use chat::Hit;

/// Where an open section came from and what the next draw scrolls to.
#[derive(Default)]
pub(super) struct SectionScroll {
    pub(super) next: Option<Scroll>,
    /// A section opened at the end of the chat: new output must not push it away (the stream does
    /// not follow the end until the owner goes back to it).
    pub(super) hold: bool,
    /// Per open section: the screen row of its head when it was opened. Gone once the owner
    /// scrolled the whole section off the screen.
    opened_at: HashMap<Hit, usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Scroll {
    /// Toggled in place: its rows before, its head above the screen then.
    Toggled { hit: Hit, rows: usize, above: bool },
    /// Reached from elsewhere (the checks pane): its head goes to the top row.
    Jump(Hit),
}

impl View {
    /// Section HIT changed its fold: the next draw has its new rows and scrolls only as needed.
    pub(super) fn section_toggled(&mut self, hit: Hit) {
        let height = usize::from(self.layout.stream_rect.height);
        let (head, rows) = self.stream.drawn.section_rows(hit).unwrap_or_default();
        let above = head < self.stream_top(height);

        self.stream.sections.next = Some(Scroll::Toggled { hit, rows, above });
        self.stream.sections.hold = true;
        self.stream.dirty = true;
    }

    /// The scroll of a section that was toggled or jumped to, after the anchor kept the top row.
    pub(super) fn apply_section_scroll(&mut self, height: usize) {
        let Some(scroll) = self.stream.sections.next.take() else {
            return;
        };

        let (Scroll::Toggled { hit, .. } | Scroll::Jump(hit)) = scroll;
        let Some((head, rows)) = self.stream.drawn.section_rows(hit) else {
            return;
        };

        let top = self.stream_top(height);
        let opened_at = &mut self.stream.sections.opened_at;

        let top = match scroll {
            Scroll::Jump(_) => head,
            Scroll::Toggled { rows: before, .. } if rows > before => {
                // scrolled back, the fold line covers the bottom row
                let missing = (head + rows + 1).saturating_sub(top + height);

                opened_at.insert(hit, head.saturating_sub(top));
                (top + missing).min(head)
            }
            Scroll::Toggled { above: true, .. } => head.saturating_sub(opened_at.remove(&hit).unwrap_or(0)),
            Scroll::Toggled { .. } => top,
        };

        self.stream.back = self.stream.drawn.rows.len().saturating_sub(top + height);
    }

    fn stream_top(&self, height: usize) -> usize {
        self.stream.drawn.rows.len().saturating_sub(self.stream.back + height)
    }

    /// The head of the open section the top row of the stream is in the middle of: it stays on
    /// that row while the owner reads the section.
    pub(super) fn pinned_head(&self, top: usize) -> Option<usize> {
        let drawn = &self.stream.drawn;
        let hit = drawn.bodies.get(&top)?;
        if drawn.hits.contains_key(&top) || drawn.bodies.get(&(top + 1)) != Some(hit) {
            return None;
        }

        drawn
            .section_rows(*hit)
            .map(|(head, _)| head)
            .filter(|&head| head < top)
    }

    pub(super) fn draw_pinned_head(&mut self, frame: &mut Frame, window: &StreamFrame) {
        self.forget_sections_left(window);

        let Some(head) = self.pinned_head(window.start + window.cut) else {
            return;
        };

        let area = Rect {
            height: 1,
            ..window.shown
        };

        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(self.stream.drawn.rows[head].line.clone()), area);
    }

    /// A section scrolled off the screen: closing it no longer goes back to where it was opened.
    fn forget_sections_left(&mut self, window: &StreamFrame) {
        let StreamState { sections, drawn, .. } = &mut self.stream;

        sections.opened_at.retain(|hit, _| {
            drawn
                .section_rows(*hit)
                .is_some_and(|(head, rows)| head < window.end && head + rows > window.start)
        });
    }
}

impl StreamState {
    /// Back to the end of the chat, following it.
    pub(super) fn go_live(&mut self) {
        self.back = 0;
        self.sections.hold = false;
    }
}
