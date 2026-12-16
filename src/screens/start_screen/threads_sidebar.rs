//! The threads sidebar of the start screen: the thread list left of every tab and of its header,
//! as in a thread (alt+t: its keys and back).

use super::{App, Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Position, Rect, theme};
use crate::features::thread_list::{CardsAt, Keys, Out};

/// The content keeps this many columns at least right of the sidebar.
const CONTENT_MIN: u16 = 60;

#[derive(Default)]
pub(super) struct ThreadsSidebar {
    /// The sidebar as drawn (0 width: off).
    pub(super) rect: Rect,
    /// The list has the keys (alt+t, a click on it; alt+t, esc, tab or a click out of it: the
    /// tab's content again).
    pub(super) keys: bool,
    /// The tabs row had the keys before the list: alt+t and esc give them back to it.
    from_tabs: bool,
    /// Why the last draw had 0 room for the list.
    blocked: Option<String>,
}

impl ThreadsSidebar {
    pub(super) fn shown(&self) -> bool {
        self.rect.width > 0
    }
}

impl App {
    fn threads_sidebar_on(&mut self, area: Rect) -> bool {
        let needs = crate::ui::sidebar::width(area.width) + 1 + CONTENT_MIN;
        let sidebar = &mut self.thread_list.sidebar;

        crate::ui::sidebar::settle(sidebar.keys);

        sidebar.blocked = crate::ui::sidebar::no_room(area, needs, 0);

        // the agent form: a screen of its own, 0 sidebar. Settings: their rows need the width, the
        // list shows only while it has the keys
        let agent_form = matches!(self.overlays.modal, Some(super::Modal::Agent(_)));
        let settings = self.tab == super::Tab::Settings && !sidebar.keys;

        sidebar.blocked.is_none() && !agent_form && !settings && !crate::ui::sidebar::hidden()
    }

    /// The sidebar in its columns of AREA, from the top: AREA right of it (0 sidebar: AREA).
    pub(super) fn draw_threads_sidebar(&mut self, frame: &mut Frame, area: Rect) -> Rect {
        let shown = self.threads_sidebar_on(area);

        // the window shrank under the threads: their keys go back
        if !shown && self.thread_list.sidebar.keys {
            self.leave_threads();
            self.toast_blocked();
        }

        if !shown {
            self.thread_list.sidebar.rect = Rect::default();
            return area;
        }

        let sidebar = &mut self.thread_list.sidebar;

        // 0 divider: the sidebar's solid bg ends 1 empty column left of the content
        let width = crate::ui::sidebar::width(area.width);
        let rect = Rect { width, ..area };
        let keys = sidebar.keys;

        sidebar.rect = rect;
        crate::ui::sidebar::title(frame, rect, "threads", keys);

        let list = &mut self.thread_list.tlist;

        list.cards_at = CardsAt::Flush;
        list.keys = if keys { Keys::Held } else { Keys::Away };

        let inner = Rect {
            x: rect.x + 1,
            y: rect.y + 1,
            width: rect.width - 2,
            height: rect.height.saturating_sub(1),
        };

        super::draw::draw_thread_list(self, frame, inner);
        theme::fill(frame.buffer_mut(), rect, theme::section());

        Rect {
            x: area.x + width + 1,
            width: area.width - width - 1,
            ..area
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

    /// alt+t: there and back. The list takes the keys (a hidden sidebar shows while it has them);
    /// in the list: the keys go back where they were.
    pub(super) fn toggle_sidebar(&mut self) {
        if self.thread_list.sidebar.keys {
            self.leave_threads();
        } else if self.overlays.modal.is_some() {
            // a dialog keeps the keys
        } else if !self.toast_blocked() {
            self.focus_threads_sidebar();
        }
    }

    /// Why the window has 0 room for the threads, as a toast; false: it has room.
    fn toast_blocked(&mut self) -> bool {
        let Some(why) = self.thread_list.sidebar.blocked.clone() else {
            return false;
        };

        self.toast(why, true);

        true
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

    /// Where alt+t and esc bring the keys back to.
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
        // a draw with 0 room for the sidebar takes its keys: 0 wait for 1st frame's rect
        self.thread_list.sidebar.keys && !crate::ui::sidebar::hidden()
    }

    /// A key while the sidebar's list has the keys: esc, tab give the keys back; a letter the
    /// list leaves: its command (`commands_threads`). True: the key was the sidebar's.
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
            self.thread_list.sidebar.keys = false;
            return true;
        }

        if free && key.code == KeyCode::Esc && list.sel.is_empty() {
            self.leave_threads();
            return true;
        }

        match self.threads_list_key(key) {
            Out::Open(card) => self.open_card(&card),
            Out::Up => {
                self.thread_list.sidebar.keys = false;
                self.tabs_focus = true;
            }
            Out::Pass => super::list_input::threads_other_key(self, key),
            Out::None | Out::Home => {}
        }

        true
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
