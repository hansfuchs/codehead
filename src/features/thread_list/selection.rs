use super::chains::Place;
use super::{Card, Focus, KeyEvent, Mode, Position, Rect, ThreadList, View, thread_card};

impl ThreadList {
    /// Section of card C: 0 open (working, a question, work not in the base yet, 0 code yet, 0
    /// landed state read yet), 1 stale (open, 0 code, idle 3 days), 2 shipped. The owner's mark
    /// wins over all but an agent at work.
    pub(super) fn section(card: &Card) -> u8 {
        let stale = || card.stale(crate::engine::now_ms());

        if card.agents.busy {
            0
        } else if card.mark.is_some() {
            u8::from(card.shipped()) * 2
        } else if card.land.as_ref().is_some_and(crate::domain::landed::Land::open) {
            0
        } else if card.agents.blocked {
            u8::from(stale())
        } else if card.shipped() {
            2
        } else {
            u8::from(stale())
        }
    }
    /// The cards of the view (filter, repo tabs, space pick applied), match / activity order.
    pub(super) fn base(&self) -> Vec<usize> {
        let pick = self.space_pick();
        let mut base = base_thread_list(self);

        base.retain(|&i| crate::ui::space_filter::passes(pick.as_deref(), self.cards[i].space.as_deref()));
        base
    }
    /// `base` before the space pick: the counts of the row `space`.
    pub(super) fn base_of_all_spaces(&self) -> Vec<usize> {
        base_thread_list(self)
    }
    /// The cards of the view, status tab applied (active: by section, then match / activity).
    pub(crate) fn visible(&self) -> Vec<usize> {
        self.rows().into_iter().map(|(i, _)| i).collect()
    }
    /// `visible` with each row's place in its chain (1 row per folded chain).
    pub(super) fn rows(&self) -> Vec<(usize, Place)> {
        let base = self.base();
        let mut rows = base.clone();

        if self.has_stats() {
            let tab = self.stat_tab();

            rows.retain(|&i| tab.keeps(Self::section(&self.cards[i])));
            rows.sort_by_key(|&i| Self::section(&self.cards[i]));
        }

        super::chains::fold_rows(&self.cards, rows, &base, &self.unfolded)
    }
    pub(crate) fn current(&self) -> Option<&Card> {
        self.visible().get(self.cursor).map(|&i| &self.cards[i])
    }
    /// The targets of an action: the selection, else the card under the cursor.
    pub(super) fn targets(&self) -> Vec<Card> {
        if !self.sel.is_empty() {
            return self
                .visible()
                .into_iter()
                .map(|i| self.cards[i].clone())
                .filter(|card| self.sel.contains(&card.id))
                .collect();
        }

        self.current().cloned().into_iter().collect()
    }
    /// Rows of the view (the host's views: their count).
    pub(super) fn count(&self) -> usize {
        match self.view {
            View::Worktrees => self.extra[0].0,
            View::Claude => self.extra[1].0,
            _ => self.visible().len(),
        }
    }
    pub(super) fn type_filter(&mut self, key: KeyEvent) {
        let before = self.filter.text();

        self.filter.key(key);

        if self.filter.text() != before {
            self.cursor = 0;
            self.offset = 0;
        }
    }
    /// The switcher's cursor on the 1st thread that is not the one in view (the previous
    /// thread: `ctrl+p` `enter` goes back to it), until a key moves it.
    pub(crate) fn prefer_other(&mut self) {
        if !self.pick_other {
            return;
        }

        let here = self.here.as_deref();

        if let Some(row) = self
            .visible()
            .iter()
            .position(|&i| Some(self.cards[i].id.as_str()) != here)
        {
            self.cursor = row;
        }
    }
    /// The cursor on the card of the thread in view (if the card shows).
    pub(crate) fn cursor_to_here(&mut self) {
        let here = self.here.as_deref();

        if let Some(row) = self
            .visible()
            .iter()
            .position(|&i| Some(self.cards[i].id.as_str()) == here)
        {
            self.cursor = row;
        }
    }
    /// The host's top row: ↑ goes to the view tabs.
    pub(crate) fn focus_views(&mut self) {
        self.focus = Focus::Views;
    }
    /// A card / tab under AT (hover).
    pub(crate) fn row_at(&self, at: Position) -> Option<Rect> {
        self.hit_regions
            .act_rows
            .iter()
            .map(|(rect, _)| *rect)
            .chain(self.hit_regions.rows.iter().map(|(rect, _)| *rect))
            .find(|rect| rect.contains(at))
    }
}

fn base_thread_list(state: &ThreadList) -> Vec<usize> {
    if !state.view.cards() {
        return Vec::new();
    }

    let tab = state.repo_tab();
    let archived = state.view == View::Archived;
    let query = state.filter.text();

    // the menu's switcher: a typed name finds the thread in every repo, archived ones too
    let everywhere = state.mode == Mode::Switch && !query.trim().is_empty();

    thread_card::filter(&state.cards, &query)
        .into_iter()
        .filter(|&i| everywhere || (state.cards[i].archived() == archived && tab.keeps(state.cards[i].repo.as_deref())))
        .collect()
}
