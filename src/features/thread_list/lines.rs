//! The list in a small window: 1 row per card, the groups' headings on rows of their own.

use super::chains::Place;
use super::groups::Heading;
use super::{CardsAt, Focus, Frame, Keys, Line, Paragraph, Rect, RepoTab, StatusTab, ThreadList, thread_card};

/// A row of the list.
enum Row {
    Heading(Heading),
    /// The card at this position of `visible`.
    Card(usize),
}

impl ThreadList {
    /// The list as a box in a small window: every repo, every status, 0 tab rows.
    pub(crate) fn in_lines(mut self) -> Self {
        self.cards_at = CardsAt::Lines;
        self.repo_pick = Some(RepoTab::All);
        self.stat_pick = Some(StatusTab::All);
        self
    }

    pub(super) fn draw_lines(&mut self, frame: &mut Frame, area: Rect, tick: usize) {
        let places = self.rows();

        if places.is_empty() {
            super::draw_helpers::draw_cards_msg(frame, area, self);
            return;
        }

        self.cursor = self.cursor.min(places.len() - 1);

        let rows: Vec<Row> = self
            .headings(&places)
            .into_iter()
            .enumerate()
            .flat_map(|(pos, heading)| heading.map(Row::Heading).into_iter().chain([Row::Card(pos)]))
            .collect();

        self.scroll_to_cursor(&rows, area.height);

        let shown = rows.iter().skip(usize::from(self.offset));

        for (y, row) in (area.y..area.bottom()).zip(shown) {
            let rect = Rect { y, height: 1, ..area };

            match row {
                Row::Heading(heading) => frame.render_widget(Paragraph::new(Line::from(heading.spans())), rect),
                Row::Card(pos) => self.draw_line(frame, rect, *pos, &places, tick),
            }
        }
    }

    fn draw_line(&mut self, frame: &mut Frame, rect: Rect, pos: usize, places: &[(usize, Place)], tick: usize) {
        let focused = self.focus == Focus::List && self.keys == Keys::Held;
        let card = &self.cards[places[pos].0];
        let look = thread_card::Look {
            cursor: match (focused, pos == self.cursor) {
                (false, _) => thread_card::Cursor::Off,
                (true, true) => thread_card::Cursor::On,
                (true, false) => thread_card::Cursor::Elsewhere,
            },
            here: self.here.as_deref() == Some(card.id.as_str()),
            age: true,
            tags: &[],
            mark: (!self.sel.is_empty()).then(|| self.sel.contains(&card.id)),
            inset: places[pos].1.indent(),
        };

        thread_card::draw_row(frame.buffer_mut(), rect, card, look, tick);
        self.hit_regions.rows.push((rect, pos));
    }

    /// The cursor's row (the heading above it too) in a list of HEIGHT rows.
    fn scroll_to_cursor(&mut self, rows: &[Row], height: u16) {
        let cursor = rows
            .iter()
            .position(|row| matches!(row, Row::Card(pos) if *pos == self.cursor))
            .unwrap_or(0);
        let headed = cursor > 0 && matches!(rows[cursor - 1], Row::Heading(_));
        let top = (cursor - usize::from(headed)) as u16;

        self.offset = self
            .offset
            .min(top)
            .max((cursor as u16 + 1).saturating_sub(height))
            .min((rows.len() as u16).saturating_sub(height));
    }
}
