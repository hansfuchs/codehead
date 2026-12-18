use super::{Duration, Frame, Line, Pane, Paragraph, Rect, Region, Span, View, theme};
use crate::ui::keys::SEND_KEY;
use std::fmt::Write as _;

impl View {
    pub(super) fn draw_footer(&mut self, frame: &mut Frame, foot: Rect) {
        // the mode the keys are in: a badge left, the keys right of it
        let badge = self
            .mode()
            .map_or_default(|(label, risky)| theme::mode_badge(label, risky));
        let badge_w = (badge.iter().map(|span| span.content.chars().count()).sum::<usize>() as u16).min(foot.width);
        let room = (foot.width - badge_w).saturating_sub(1);

        // the prompt has the keys: its main keys, the others in the quick modal
        let keys = if self.prompt_keys() {
            self.prompt_footer()
        } else {
            self.pane_keys()
        };

        let held = if badge_w == 0 { "" } else { theme::way_out(&keys) };

        // footer: keys or toast right, with a badge the way out left of the toast
        let right = match &self.toast {
            Some((toast, at)) if at.elapsed() < Duration::from_secs(3) => toast_line(toast, held, room),
            _ => footer_line(keys.trim_end(), room),
        };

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

    fn prompt_footer(&self) -> String {
        let [sidebar, quick] = crate::infra::config::host_key_labels();

        let mut keys = format!("{SEND_KEY}: send · ");

        if let Some(escape) = self.escape_hint() {
            let _ = write!(keys, "{escape} · ");
        }

        if self.panes.pane == Pane::Code {
            keys.push_str("alt+1 / F1: editor · ");
        }

        let _ = write!(keys, "{sidebar}: threads · {quick}: quick · ctrl+.: actions");

        if self.panes.pane != Pane::Code {
            keys.push_str(" · ctrl+f: search the chat");
        }

        let _ = write!(keys, " · {}: next thread", crate::infra::config::next_key().label);

        keys
    }

    /// The prompt takes the keys (not a side view, not the sidebar).
    pub(super) fn prompt_keys(&self) -> bool {
        (!self.side_view() || self.panes.prompt_focus) && !self.sidebar.keys && self.agents.agents_focus.is_none()
    }

    /// Where esc brings the keys back to.
    fn sidebar_back(&self) -> &'static str {
        match self.sidebar.before {
            Some(Region::View) if self.panes.pane == Pane::Code => "editor",
            Some(Region::View | Region::Panel | Region::Repos) => "view",
            Some(Region::Ask) => "question",
            _ => "prompt",
        }
    }

    /// The keys of the part that takes the keys now, as a hint line: the footer of a side
    /// view, the quick modal.
    pub(super) fn pane_keys(&self) -> String {
        let side = !self.panes.prompt_focus;
        let [sidebar, quick] = crate::infra::config::host_key_labels();
        let back = self.sidebar_back();

        if self.agents.agents_focus.is_some() {
            return format!("esc: {back} · {sidebar}: hide · ←→: agent · ↑↓: move · enter / 1-3: run · f: flow");
        }

        if self.sidebar.keys {
            return format!(
                "esc: {back} · {sidebar}: hide · enter: open · ↑↓: move · ctrl+f: filter · ctrl+.: actions"
            );
        }

        match self.panes.pane {
            Pane::Changes if side && self.checkout_state.repo_focus => {
                repo_hints(self.checkout_state.branch_focus, self.checkout_state.branch_pick()).into()
            }
            Pane::Changes if side => self.panes.changes.hints().into(),
            Pane::Merge if side => self.merge_state.merge.hints(),
            Pane::Files if side => "j k: move · ctrl+f: filter · e: IDE · S S: share · ctrl+.: actions".into(),
            Pane::Code if side && self.code_shown() => {
                format!("alt+1 / F1: prompt · {sidebar}: threads · {quick}: quick · alt+2-5: tabs")
            }
            Pane::Code => "alt+1 / F1: editor · tab / shift+tab: panes · esc: interrupt · esc esc: codehead".into(),
            Pane::Chat => "tab / shift+tab: panes · F1-F5: views · esc: interrupt · esc esc: codehead".into(),
            _ => "tab / shift+tab: panes · esc: back to the view · F1-F5: views".into(),
        }
    }
}

/// LINE's hints that fit in ROOM, 1 empty column right of them.
fn footer_line(line: &str, room: u16) -> Line<'static> {
    Line::from(theme::hints(&format!("{} ", theme::fit_hints(line, room))))
}

/// HELD (a key hint), then TOAST in the rest of ROOM.
fn toast_line(toast: &str, held: &str, room: u16) -> Line<'static> {
    let mut spans = theme::hints(theme::fit_hints(held, room));

    if !spans.is_empty() {
        spans.push(Span::raw("   "));
    }

    let rest = room.saturating_sub(Line::from(spans.clone()).width() as u16);

    spans.push(Span::styled(
        format!("{} ", theme::fit_toast(toast, rest)),
        theme::fg(theme::pal().info()),
    ));

    Line::from(spans)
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
