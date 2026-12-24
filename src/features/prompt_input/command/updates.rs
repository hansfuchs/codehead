use super::{Command, Item};

impl Command {
    pub(super) fn update_items(&mut self, items: Vec<Item>) {
        if self.items.is_empty() {
            self.items = items;
            super::set_items(self);
            return;
        }

        let depth = super::depth(self);
        let keep = self
            .matched
            .1
            .get(self.cursor[depth])
            .and_then(|&i| self.items.get(i))
            .map(|item| (item.insert.clone(), item.id.clone()));
        let query = self.matched.0.clone();

        self.items = items;

        self.items_w = super::navigation::items_width(&self.items);

        let mut matched = super::repos::visible(self, &query);

        if Command::from_top(super::level(depth, self)) && !query.is_empty() {
            matched.reverse();
        }

        self.cursor[depth] = keep
            .and_then(|(insert, id)| {
                matched
                    .iter()
                    .position(|&i| self.items[i].insert == insert && self.items[i].id == id)
            })
            .unwrap_or_else(|| self.cursor[depth].min(matched.len().saturating_sub(1)));

        self.matched = (query, matched);
    }
}
