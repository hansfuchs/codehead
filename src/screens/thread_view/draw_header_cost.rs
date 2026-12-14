use super::{Duration, Frame, Instant, Line, Msg, Pane, Paragraph, Rect, Span, View, theme};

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

/// The tokens box in COST: compact, or expanded (its section gave it more rows; the details
/// scroll in them).
pub(super) fn draw_cost(view: &mut View, frame: &mut Frame<'_>, cost: Rect) {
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
