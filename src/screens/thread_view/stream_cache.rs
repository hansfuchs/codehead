use super::{Rect, View, back_for, back_for_row, chat, item_ts, top_anchor};
impl View {
    pub(super) fn refresh_stream(&mut self, area: Rect) {
        let height = usize::from(area.height);

        let anchor = (self.stream.back > 0)
            .then(|| {
                top_anchor(
                    &self.stream.drawn.starts,
                    self.stream.drawn.rows.len(),
                    self.stream.back,
                    height,
                )
            })
            .flatten();

        self.stream.width = area.width;
        self.find.refresh(&self.thread);
        let logged = self.thread.items.len();

        append_live_text(self);
        append_pending(self);
        let fold = chat::Fold {
            runs: &self.stream.open,
            all_runs: self.stream.all_runs,
            thoughts: self.stream.thoughts,
            open_thoughts: &self.stream.open_thoughts,
            all_thoughts: self.stream.all_thoughts,
        };

        // the last frame's rows: its earlier turns stay, only the current one is drawn
        let shown = std::mem::take(&mut self.stream.drawn);
        let previous = self.stream.full.take().unwrap_or(shown);

        let full = chat::draw_reusing(
            &self.thread,
            (self.stream.look, area.width),
            &self.colors_now(),
            &self.agents.models,
            &fold,
            &self.ask,
            previous,
        );

        // an agent picked: the other items hide (live items past the log stay)
        if self.find.filtering() {
            self.stream.drawn = full.only(|i| i >= logged || self.find.is_hit(i));
            self.stream.full = Some(full);
        } else {
            self.stream.drawn = full;
        }

        self.thread.items.truncate(logged);
        self.stream.dirty = false;

        if let Some(anchor) = anchor {
            self.stream.back = back_for(&self.stream.drawn.starts, self.stream.drawn.rows.len(), anchor, height);
        }

        apply_message_jump(self, height);
        apply_search_jump(self, height);
        apply_section_scroll(self, height);
    }
}

fn append_live_text(view: &mut View) {
    let now = crate::engine::now_ms();

    for (agent, text) in &view.stream.live {
        view.thread.items.push(chat::Item::Text {
            agent: agent.clone(),
            text: text.clone(),
            ts: now,
            thoughts: Vec::new(),
            key: 0,
        });
    }
}

/// Sent messages the log does not show yet: owner messages at the end, drawn as the log's copy
/// will be (0 jump when it comes).
fn append_pending(view: &mut View) {
    let now = crate::engine::now_ms();
    let to = view.recipients();

    for (text, sent, _) in &view.prompt.pending {
        view.thread.items.push(chat::Item::Prompt {
            from: "owner".into(),
            to: to.clone(),
            text: text.clone(),
            ts: now.saturating_sub(sent.elapsed().as_millis() as u64),
        });
    }
}

fn apply_message_jump(view: &mut View, height: usize) {
    let Some(ts) = view.stream.jump.take() else {
        return;
    };

    // exact (a search hit), else the 1st message at / after it (a notification's event)
    let items = &view.thread.items;

    let at = items
        .iter()
        .position(|item| item_ts(item) == Some(ts))
        .or_else(|| items.iter().position(|item| item_ts(item).is_some_and(|at| at >= ts)))
        .or_else(|| items.len().checked_sub(1));

    match at {
        Some(i) => {
            view.stream.back = back_for(&view.stream.drawn.starts, view.stream.drawn.rows.len(), (i, 0), height)
                .saturating_add(2)
                .min(view.stream.drawn.rows.len().saturating_sub(height));
            view.stream.flash = Some(i);
        }
        None => view.toast("search: the message is gone from the stream"),
    }
}

fn apply_search_jump(view: &mut View, height: usize) {
    if let Some(i) = view.find_to.take().filter(|&i| i < view.stream.drawn.starts.len()) {
        let total = view.stream.drawn.rows.len();

        view.stream.back = back_for(&view.stream.drawn.starts, total, (i, 0), height)
            .saturating_add(height / 3)
            .min(total.saturating_sub(height));
    }
}

/// A section the owner toggled or picked (a check). Open: its 1st row goes to the top row of the
/// stream (HEIGHT rows, of this draw's area: every screen and layout); the stream ends before the
/// 1st row reaches the top: its last row goes to the bottom row. Folded by a click: the stream
/// stays (its 1st row on screen), else its 1st row goes to the top row (it was above); folded
/// else: its last row goes to the bottom row.
fn apply_section_scroll(view: &mut View, height: usize) {
    let Some((hit, before, top)) = view.stream.to_section.take() else {
        return;
    };
    let Some((first, rows)) = view.stream.drawn.section_rows(hit) else {
        return;
    };

    let total = view.stream.drawn.rows.len();
    let opened = rows > before;
    let reaches_top = first + height <= total;

    // scrolled back, the fold line covers the bottom row: the section ends 1 row above it
    let to_bottom = total.saturating_sub(first + rows).saturating_sub(1);

    let back = match top {
        _ if opened && reaches_top => back_for_row(total, first, height),
        Some(top) if !opened => back_for_row(total, top.min(first), height),
        _ => to_bottom,
    };

    view.stream.back = back.min(total.saturating_sub(height));
}
