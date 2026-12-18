//! The threads sidebar of the start screen: the thread list left of every tab and of its header,
//! as in a thread (alt+t hides and shows it).

use super::{App, Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Position, Rect, theme};
use crate::features::thread_list::{CardsAt, Keys, Out};

/// The content keeps this many columns at least right of the sidebar.
const CONTENT_MIN: u16 = 60;

#[derive(Default)]
pub(super) struct ThreadsSidebar {
    /// The sidebar as drawn (0 width: off).
    pub(super) rect: Rect,
    /// The list has the keys (alt+t shows it with them, a click on it; esc, tab or a click out of
    /// it: the tab's content again).
    pub(super) keys: bool,
    /// The tabs row had the keys before the list: esc and a hide give them back to it.
    from_tabs: bool,
    /// 0 room for the list and the content: the list takes the window while it has the keys.
    narrow: bool,
}

impl ThreadsSidebar {
    pub(super) fn shown(&self) -> bool {
        self.rect.width > 0
    }

    /// The list is on screen in the content's place.
    pub(super) fn covers(&self) -> bool {
        self.narrow && self.shown()
    }
}

impl App {
    fn threads_sidebar_on(&mut self, area: Rect) -> bool {
        let needs = crate::ui::sidebar::width(area.width) + 1 + CONTENT_MIN;
        let sidebar = &mut self.thread_list.sidebar;

        crate::ui::sidebar::settle(sidebar.keys);

        sidebar.narrow = area.width < needs;

        // the agent form: a screen of its own, 0 sidebar
        let agent_form = matches!(self.overlays.modal, Some(super::Modal::Agent(_)));
        let room = sidebar.keys || !self.sidebar_needs_keys();

        room && !agent_form && !crate::ui::sidebar::hidden()
    }

    /// The list shows only while it has the keys: the settings' rows need the width, a narrow
    /// window has 0 room for both.
    fn sidebar_needs_keys(&self) -> bool {
        self.tab == super::Tab::Settings || self.thread_list.sidebar.narrow
    }

    /// The sidebar in its columns of AREA, from the top: AREA right of it (0 sidebar, or it covers
    /// the content: AREA).
    pub(super) fn draw_threads_sidebar(&mut self, frame: &mut Frame, area: Rect) -> Rect {
        let shown = self.threads_sidebar_on(area);

        if !shown {
            self.leave_threads();
            self.thread_list.sidebar.rect = Rect::default();
            self.thread_list.tlist.put_away();
            return area;
        }

        let sidebar = &mut self.thread_list.sidebar;

        // 0 divider: the sidebar's solid bg ends 1 empty column left of the content
        let width = crate::ui::sidebar::width(area.width);

        let rect = if sidebar.narrow {
            Rect {
                height: area.height.saturating_sub(1),
                ..area
            }
        } else {
            Rect { width, ..area }
        };

        let keys = sidebar.keys;

        sidebar.rect = rect;
        crate::ui::sidebar::title(frame, rect, "threads", keys);

        let list = &mut self.thread_list.tlist;

        list.cards_at = CardsAt::Flush;
        list.keys = if keys { Keys::Held } else { Keys::Away };

        let inner = Rect {
            x: rect.x + 1,
            y: rect.y + 1,
            width: rect.width.saturating_sub(2),
            height: rect.height.saturating_sub(1),
        };

        super::draw::draw_thread_list(self, frame, inner);
        theme::fill(frame.buffer_mut(), rect, theme::section());

        if self.thread_list.sidebar.covers() {
            return area;
        }

        Rect {
            x: area.x + width + 1,
            width: area.width - width - 1,
            ..area
        }
    }

    /// The columns the hidden threads sidebar takes of a window WINDOW wide once it shows.
    pub(super) fn threads_columns(&self, window: u16) -> u16 {
        if self.thread_list.sidebar.shown() {
            0
        } else {
            crate::ui::sidebar::width(window) + 1
        }
    }

    /// The thread list's keys (its actions, a filter): the sidebar on, its list with them.
    pub(super) fn focus_threads_sidebar(&mut self) {
        if crate::ui::sidebar::hidden() {
            crate::ui::sidebar::peek();
            self.refresh_threads();
        }

        self.enter_threads();
        self.thread_list.tlist.focus = crate::features::thread_list::Focus::List;
    }

    /// alt+t: on screen, the sidebar goes for the session (its keys back where they were); else it
    /// shows with the keys. Where it shows only with the keys, the key hides it there alone.
    pub(super) fn toggle_sidebar(&mut self) {
        // a dialog keeps the keys
        if self.overlays.modal.is_some() || self.thread_list.tlist.editing() {
            return;
        }

        let on_screen = self.thread_list.sidebar.shown() || self.sidebar_keys();

        if on_screen {
            self.leave_threads();
            self.thread_list.sidebar.rect = Rect::default();
            self.thread_list.tlist.put_away();
        } else {
            self.focus_threads_sidebar();
        }

        if self.sidebar_needs_keys() {
            return;
        }

        if on_screen {
            crate::ui::sidebar::hide();
        } else {
            crate::ui::sidebar::show();
        }
    }

    /// The next-thread key.
    pub(super) fn open_next_thread(&mut self) {
        // a dialog keeps the keys
        if self.overlays.modal.is_some() || self.thread_list.tlist.editing() {
            return;
        }

        match self.thread_list.tlist.next_that_waits() {
            Some(card) => self.open_card(&card),
            None => self.toast(crate::features::thread_list::NONE_WAITS, false),
        }
    }

    fn enter_threads(&mut self) {
        let sidebar = &mut self.thread_list.sidebar;

        if !sidebar.keys {
            sidebar.keys = true;
            sidebar.from_tabs = std::mem::take(&mut self.tabs_focus);
        }
    }

    fn leave_threads(&mut self) {
        if std::mem::take(&mut self.thread_list.sidebar.keys) {
            self.tabs_focus = self.thread_list.sidebar.from_tabs;
            self.thread_list.tlist.drop_empty_filter();
        }
    }

    /// Where esc brings the keys back to.
    pub(super) fn sidebar_back(&self) -> &'static str {
        if self.thread_list.sidebar.from_tabs {
            return "tabs row";
        }

        if self.compose.screen == super::Screen::Compose {
            return "new thread";
        }

        match self.tab {
            super::Tab::Code if crate::features::code::live(&self.code_tab.dir) => "editor",
            super::Tab::Code => "code tab",
            _ => "back",
        }
    }

    /// The sidebar's list has the keys.
    pub(super) fn sidebar_keys(&self) -> bool {
        self.thread_list.sidebar.keys && !crate::ui::sidebar::hidden()
    }

    /// A key while the sidebar's list has the keys: esc, tab give the keys back; ctrl+. on a row
    /// of the views worktrees / claude: its actions. True: the key was the sidebar's.
    pub(super) fn threads_sidebar_key(&mut self, key: KeyEvent) -> bool {
        if !self.sidebar_keys() {
            return false;
        }

        let list = &self.thread_list.tlist;
        let free = !list.modal();

        // a main tab: the header's key (`key_tabs`)
        if free && crate::features::code::tab_key(&key, super::MAIN_TABS.len()).is_some() {
            return false;
        }

        if free && matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.leave_threads();
            self.tabs_focus = false;
            return true;
        }

        if key.code == KeyCode::Esc && !list.holds_esc() {
            self.leave_threads();
            return true;
        }

        match self.threads_list_key(key) {
            Out::Pass if crate::ui::context_menu::is_key(&key) => self.open_ctx(),
            out => self.threads_out(&out),
        }

        true
    }

    /// What the thread list asks of this screen.
    pub(super) fn threads_out(&mut self, out: &Out) {
        match out {
            Out::Open(card) => self.open_card(card),
            Out::Context => self.toggle_context(),
            Out::Up => {
                self.thread_list.sidebar.keys = false;
                self.tabs_focus = true;
            }
            Out::Pass | Out::None | Out::Home => {}
        }
    }

    /// The sidebar's mouse: a click on it gives it the keys, a click out of it the tab's content.
    /// True: the event was the sidebar's.
    pub(super) fn threads_sidebar_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        let rect = self.thread_list.sidebar.rect;
        let down = matches!(event.kind, MouseEventKind::Down(_));

        if rect.width == 0 {
            return false;
        }

        if down && rect.contains(at) {
            self.enter_threads();
        } else if down {
            self.thread_list.sidebar.keys = false;
        }

        if !rect.contains(at) {
            return false;
        }

        super::mouse_lists::mouse_thread_list_view(self, event, at, down);

        true
    }
}
