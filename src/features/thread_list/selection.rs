use super::chains::Place;
use super::{Card, Focus, KeyEvent, ThreadList, View, thread_card};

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
    /// The cards of the view, status tab applied (active: by group, with words in the filter by
    /// section; then match / activity).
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
            self.order(&mut rows);
        }

        super::chains::fold_rows(&self.cards, rows, &base, &self.unfolded)
    }
    fn order(&self, rows: &mut [usize]) {
        if self.grouped() {
            rows.sort_by_key(|&i| super::groups::rank(&self.cards[i]));
        } else {
            rows.sort_by_key(|&i| Self::section(&self.cards[i]));
        }
    }
    /// The groups order the list: 0 text in the filter (else the best match comes first).
    pub(super) fn grouped(&self) -> bool {
        self.has_stats() && self.filter.text().trim().is_empty()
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

    /// The list is off the screen: its dropdown and its question give their keys back,
    /// 0 rows take a click. The typed filter stays.
    pub(crate) fn put_away(&mut self) {
        self.job_state.actions = None;
        self.job_state.pending = None;
        self.hit_regions.rows.clear();
        self.hit_regions.act_rows.clear();
    }

    /// The keys leave the list: a filter with 0 matches goes, else the next look shows 0 threads.
    pub(crate) fn drop_empty_filter(&mut self) {
        if !self.filter.text().trim().is_empty() && self.count() == 0 {
            self.filter.set_text("");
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
}

fn base_thread_list(state: &ThreadList) -> Vec<usize> {
    if !state.view.cards() {
        return Vec::new();
    }

    let tab = state.repo_tab();
    let archived = state.view == View::Archived;
    let query = state.filter.text();

    // a typed name finds the thread in every repo, archived ones too
    let everywhere = !query.trim().is_empty();

    thread_card::filter(&state.cards, &query)
        .into_iter()
        .filter(|&i| everywhere || (state.cards[i].archived() == archived && tab.keeps(state.cards[i].repo.as_deref())))
        .collect()
}
