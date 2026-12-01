use super::{
    Block, Borders, Edit, Frame, Line, Menu, Merge, Paragraph, PrRef, Rect, SLEEP, Span, Stop, Sub, UnicodeWidthStr,
    shift, theme, view_tabs,
};

impl Merge {
    pub(super) fn draw_now(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        draw_merge(self, frame, area, focused);
    }

    /// The open dropdown (status, own comment, labels) under its stop.
    pub(super) fn draw_menu(&mut self, frame: &mut Frame, focused: bool) {
        draw_dropdown(self, frame, focused);
    }
}

fn draw_merge(merge: &mut Merge, frame: &mut Frame, area: Rect, focused: bool) {
    merge.layout.area = area;
    merge.layout.hits.clear();
    merge.layout.tab_hits.clear();
    merge.layout.sub_hits.clear();
    merge.layout.menu_hits.clear();
    merge.layout.edit_rect = Rect::default();

    if area.height < 4 || area.width < 20 {
        return;
    }

    if merge.prs.is_empty() {
        let msg = if merge.assoc_busy || (merge.sources.is_some() && merge.assoc_at.is_none()) {
            format!(
                "  {} reading the pull requests of this thread…",
                crate::ui::spinner::spin()
            )
        } else {
            association_message(merge)
        };

        frame.render_widget(
            Paragraph::new(Line::styled(msg, theme::muted())).wrap(ratatui::widgets::Wrap { trim: false }),
            area,
        );
        return;
    }

    let focus = merge.tab_ref().and_then(|tab| tab.focus);
    let tabs_focused = focused && focus == Some(Stop::Tabs);
    let subs_focused = focused && focus == Some(Stop::Subs);

    // row 0: the PR tabs; row 1: the read state
    draw_pull_request_tabs(merge, frame, area, tabs_focused);
    draw_read_state(merge, frame, area);
    let sub = merge.tab_ref().map_or_default(|tab| tab.sub);
    let body = Rect {
        y: area.y + 3,
        height: area.height.saturating_sub(3),
        ..area
    };

    merge.layout.body_area = body;

    if sub == Sub::Changes {
        // the diff takes the room of the hero: the views row, then the changes view
        let row = Rect {
            x: body.x + 1,
            width: body.width.saturating_sub(2),
            height: 1,
            ..body
        };
        let diff = Rect {
            y: body.y + 1,
            height: body.height.saturating_sub(1),
            ..body
        };

        merge.layout.body_area = diff;
        draw_view_row(merge, frame, row, subs_focused);
        draw_changes(merge, frame, diff);

        return;
    }

    draw_overview(merge, frame, focused, focus, body);
}

fn draw_changes(merge: &mut Merge, frame: &mut Frame<'_>, body: Rect) {
    if let Some(view) = merge.changes_view() {
        view.draw(frame, body);

        if let Some(note) = view.take_note() {
            merge.note = Some(note);
        }
    }
}

fn association_message(merge: &Merge) -> String {
    if let Some(error) = &merge.assoc_error {
        format!("  pull requests: {error}")
    } else {
        "  0 pull requests: 0 PR of the thread's branches, 0 PR link in the thread. r: read again".to_string()
    }
}

mod tabs;
use tabs::{draw_pull_request_tabs, draw_read_state, draw_view_row, push_view_hits};
mod dropdown;
use dropdown::draw_dropdown;
mod overview;
use overview::draw_overview;
