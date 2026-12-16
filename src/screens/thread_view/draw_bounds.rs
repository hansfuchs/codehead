use super::{Frame, Pane, Paragraph, Rect, SIDEBAR_MIN, SIDEBAR_MIN_ROWS, SPLIT_MIN, View, theme};

impl View {
    pub(super) fn prepare_draw(&mut self) {
        self.auto_code();

        // an editor that ended, or never started, has 0 use for the keys
        self.panes.prompt_focus |= self.panes.pane == Pane::Code && !self.code_shown();

        let sidebar_keys = self.sidebar.keys || self.agents.agents_focus.is_some();

        crate::ui::sidebar::settle(sidebar_keys);

        if !sidebar_keys {
            self.sidebar.before = None;
        }

        // a reply note's jump: the changes view on its comment, the thread unfolded
        if let Some(id) = crate::domain::changes::threads::take_jump(&self.id) {
            self.set_pane(Pane::Changes);
            self.panes.changes.show_comment(&id);
        }

        // members set elsewhere (a reload, tests): the box order follows
        if self.agents.order.len() != self.agents.members.len()
            || !self.agents.members.iter().all(|name| self.agents.order.contains(name))
        {
            self.sync_order();
        }
    }

    /// Why the screen AREA has 0 room for the sidebar (threads, agents, tokens) left of every tab.
    fn sidebar_blocked(&self, area: Rect) -> Option<String> {
        if self.agents.members.is_empty() {
            return Some("the threads need 1 agent here · @name in the prompt brings one in".into());
        }

        crate::ui::sidebar::no_room(area, SIDEBAR_MIN, SIDEBAR_MIN_ROWS)
    }

    /// A short screen in the changes, merge or files view: the view gets the rows of the prompt.
    pub(super) fn compact(&self) -> bool {
        self.layout.short() && self.side_view()
    }

    /// The columns the wide view left of the chat fills at most. The merge view's PR text has a
    /// cap: the chat takes the columns right of it, else they stay empty.
    fn view_cap(&self, area: Rect) -> u16 {
        let room = left_share(area);

        if self.panes.pane != Pane::Merge {
            return room;
        }

        self.merge_state.merge.width_cap(room).map_or(room, |cap| cap.min(room))
    }

    pub(super) fn draw_bounds(&mut self, frame: &mut Frame) -> (Rect, Rect, Option<Rect>) {
        let full = frame.area();

        frame.render_widget(Paragraph::new("").style(theme::text()), full);
        self.layout.screen_rows = full.height;

        // the sidebar at full height on every tab; the view bar + the content right of it
        self.sidebar.blocked = self.sidebar_blocked(full);

        let fits = self.sidebar.blocked.is_none() && !crate::ui::sidebar::hidden();
        let right = self.sidebar.split(full, fits);

        // the window shrank under the threads: their keys go back
        if !fits && self.sidebar.keys {
            self.leave_sidebar();
            self.toast_blocked();
        }

        // row 0: the view bar (views of the thread, the title)
        let top = Rect {
            height: right.height.min(1),
            ..right
        };

        // 0 empty row below the view bar: the content starts right under its solid band
        let area = Rect {
            y: right.y + top.height,
            height: right.height - top.height,
            ..right
        };

        self.layout.columns = area.width;
        self.follow_width(area);

        // wide changes / merge / files view: the view left at full height; the chat column right
        // of it (the stream, the prompt) is laid out below as the whole area. SPLIT_MIN right of
        // the sidebar: the split only where the sidebar, the view and the chat all fit
        let wide = self.side_view() && self.layout.split && area.width >= SPLIT_MIN;

        self.layout.wide_split = wide;

        let (area, changes_left) = if wide {
            split_changes_left(area, self.view_cap(area))
        } else {
            (area, None)
        };

        (top, area, changes_left)
    }
}

/// The columns of AREA the view left of the chat gets at most: 3/5.
fn left_share(area: Rect) -> u16 {
    area.width * 3 / 5
}

/// AREA as the view (left, `LEFT_W` columns), 1 empty column, the chat column right of it. 0
/// divider: the chat column's solid bg sets it apart.
fn split_changes_left(area: Rect, left_w: u16) -> (Rect, Option<Rect>) {
    (
        Rect {
            x: area.x + left_w + 1,
            width: area.width - left_w - 1,
            ..area
        },
        Some(Rect { width: left_w, ..area }),
    )
}
