use super::{
    Card, Duration, EXPANDED_WIDTH, Frame, Instant, Line, MAX_COST_BOX, MIN_COST_BOX, MIN_COST_WIDTH, Msg, Pane,
    Paragraph, Rect, SQUEEZED_COST_BOX, Span, View, cards_w, theme,
};

impl View {
    pub(super) fn draw_prompt_status(&mut self, frame: &mut Frame, title: Rect) {
        let note = if self.stream.back > 0 && self.panes.pane == Pane::Chat {
            format!("↑{} · esc: live ", self.stream.back)
        } else {
            String::new()
        };

        let mut low: Vec<Span<'static>> = Vec::new();

        if !note.is_empty() {
            low.push(Span::styled(note, theme::muted()));
        }

        if let Some((new, old)) = &self.prompt.replace {
            low.push(Span::styled(format!(" on send: {new} replaces {old} "), theme::pill()));
        }

        frame.render_widget(
            Paragraph::new(Line::from(low)),
            Rect {
                x: title.x + 2,
                width: title.width.saturating_sub(2),
                ..title
            },
        );
    }

    /// The agent cards + the tokens box in HEADER (0 rows: both off, 0 click targets).
    pub(super) fn draw_header_cost(&mut self, frame: &mut Frame, header: Rect) {
        let show_cost = header.height > 0 && header.width >= MIN_COST_WIDTH;

        let cost = if show_cost {
            let width = self.cost_box_width(header.width);

            Rect {
                x: header.right() - width + 2,
                y: header.y + 1,
                width: width.saturating_sub(4),
                height: header.height.saturating_sub(2),
            }
        } else {
            Rect { width: 0, ..header }
        };

        self.draw_header(frame, header, cost);

        if show_cost {
            draw_cost(self, frame, cost);
        } else {
            // 0 box: 0 click target (the chat takes the clicks)
            self.cost_box.rect = Rect::default();
        }
    }

    /// Columns of the header's tokens box (borders incl.) in a header of HEADER columns: what the
    /// cards leave; expanded: room for the agents table, the 1st card stays.
    fn cost_box_width(&self, header: u16) -> u16 {
        let cards: Vec<Card> = self.agents.order.iter().map(|name| self.card(name)).collect();
        let (all, first) = (cards_w(&cards), cards_w(&cards[..cards.len().min(1)]));
        let room = (header + 1).saturating_sub(all);
        let beside_first = (header + 1).saturating_sub(first);

        let wanted = if self.cost_box.expanded {
            EXPANDED_WIDTH
        } else {
            MIN_COST_BOX
        };

        let min = wanted.min(beside_first).max(SQUEEZED_COST_BOX);

        room.clamp(min, MAX_COST_BOX.max(min)).min(header)
    }

    /// Rows of the header with the expanded tokens box (borders incl.) in AREA, max. half of
    /// its rows. Compact, or 0 box in the header: none.
    pub(super) fn expanded_header_rows(&self, area: Rect) -> Option<u16> {
        if area.width < MIN_COST_WIDTH {
            return None;
        }

        let inner = self.cost_box_width(area.width).saturating_sub(4);

        Some((self.expanded_cost_rows(inner)? + 2).min(area.height / 2))
    }

    /// The quick menu's tokens row: compact ↔ expanded; from another tab: the chat, expanded.
    pub(super) fn toggle_cost_box(&mut self) {
        if self.panes.pane == Pane::Chat {
            self.cost_box.toggle();
            return;
        }

        self.set_pane(Pane::Chat);
        self.cost_box.expanded = true;
        self.cost_box.scroll = 0;
    }

    /// Rows the expanded tokens box wants at WIDTH columns. Compact: none.
    pub(super) fn expanded_cost_rows(&self, width: u16) -> Option<u16> {
        if !self.cost_box.expanded {
            return None;
        }

        let next = next_message(self);
        let empty = crate::features::cost::Snap::default();
        let snap = self.cost_box.snap.as_ref().unwrap_or(&empty);
        let show = crate::features::cost::Show {
            next: &next,
            expanded: Some(crate::features::cost::Expanded { scroll: 0 }),
        };

        Some(crate::features::cost::expanded_rows(snap, show, width))
    }
}

/// The tokens box in COST: compact, or expanded (the details scroll in its rows).
fn draw_cost(view: &mut View, frame: &mut Frame<'_>, cost: Rect) {
    if view.cost_box.read_at.elapsed() > Duration::from_secs(3) {
        read_cost(view);
    }

    view.cost_box.rect = cost;

    if let Some(rows) = view.expanded_cost_rows(cost.width) {
        view.cost_box.scroll = view.cost_box.scroll.min(rows.saturating_sub(cost.height));
    }

    let next = next_message(view);

    let Some(snap) = view.cost_box.snap.as_ref() else {
        // a new thread: the last box until this one's numbers come (then it morphs)
        crate::features::cost::draw_last(frame, cost);
        return;
    };

    let show = crate::features::cost::Show {
        next: &next,
        expanded: view.cost_box.expanded.then_some(crate::features::cost::Expanded {
            scroll: view.cost_box.scroll,
        }),
    };

    crate::features::cost::draw_in(frame, cost, snap, show);
}

fn next_message(view: &View) -> crate::features::cost::Next {
    crate::features::cost::Next {
        to: view.recipients(),
        chars: view.prompt.input.text().chars().count(),
    }
}

fn read_cost(view: &mut View) {
    view.cost_box.read_at = Instant::now();
    let (id, tx) = (view.id.clone(), view.tx.clone());

    std::thread::spawn(move || {
        let _ = tx.send(Msg::Cost(Box::new(crate::features::cost::snapshot(&id))));
    });
}
