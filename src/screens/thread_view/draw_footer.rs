use super::{Duration, Frame, Line, Pane, Paragraph, Rect, Span, View, theme};

impl View {
    pub(super) fn draw_footer(&mut self, frame: &mut Frame, foot: Rect) {
        // footer: keys or toast right
        let right = match &self.toast {
            Some((toast, at)) if at.elapsed() < Duration::from_secs(3) => {
                Line::from(Span::styled(format!("{toast} "), theme::fg(theme::pal().info())))
            }
            // the prompt has the keys: 4 keys, the others in the quick modal
            _ if self.prompt_keys() => Line::from(theme::hints(&format!(
                "{}: sidebar · {}: quick · ctrl+.: actions · ctrl+f: search ",
                crate::infra::config::sidebar_key().label,
                crate::infra::config::quick_key().label
            ))),
            _ => Line::from(theme::hints(&format!("{} ", self.pane_keys().trim_end()))),
        };

        // the mode the keys are in: a badge left, the keys right of it
        let badge = self
            .mode()
            .map_or_default(|(label, risky)| theme::mode_badge(label, risky));
        let badge_w = (badge.iter().map(|span| span.content.chars().count()).sum::<usize>() as u16).min(foot.width);

        frame.render_widget(Paragraph::new(Line::from(badge)), Rect { width: badge_w, ..foot });
        frame.render_widget(
            Paragraph::new(right).right_aligned(),
            Rect {
                x: foot.x + badge_w,
                width: foot.width - badge_w,
                ..foot
            },
        );
    }

    /// The prompt takes the keys (not a side view, not the agents box).
    pub(super) fn prompt_keys(&self) -> bool {
        (self.panes.pane == Pane::Chat || self.panes.prompt_focus) && self.agents.agents_focus.is_none()
    }

    /// The keys of the part that takes the keys now, as a hint line: the footer of a side
    /// view, the quick modal.
    pub(super) fn pane_keys(&self) -> String {
        let side = !self.panes.prompt_focus;

        if self.agents.agents_focus.is_some() {
            return "←→: agent · ↑↓ · enter · 1-3 · f: flow · esc: prompt".into();
        }

        match self.panes.pane {
            Pane::Changes if side && self.checkout_state.repo_focus => {
                repo_hints(self.checkout_state.branch_focus, self.checkout_state.branch_pick()).into()
            }
            Pane::Changes if side => self.panes.changes.hints().into(),
            Pane::Merge if side => self.merge_state.merge.hints(),
            Pane::Files if side => "j k: move · ctrl+f: filter · e: IDE · S S: share · ctrl+.: actions".into(),
            Pane::Chat => "tab · shift+tab: panes · F1-F4: views · esc: interrupt · esc esc: codehead".into(),
            _ => "tab · shift+tab: panes · esc: back to the view · F1-F4: views".into(),
        }
    }
}

/// The keys of the repo tabs (`branch_focus`: of the branch tabs; `branch_pick`: they take keys).
fn repo_hints(branch_focus: bool, branch_pick: bool) -> &'static str {
    if branch_focus {
        return "←→: branch · ↑: repo · ↓ / enter / esc: the changes";
    }

    if branch_pick {
        return "←→: repo · ↓: branch · enter / esc: the changes";
    }

    "←→: repo · ↓ / enter / esc: the changes"
}
