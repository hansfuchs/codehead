//! The threads popup of the start screen: the thread list in a box over every tab, as over a
//! thread (alt+t opens and closes it).

use super::{App, Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Position, Rect};
use crate::features::thread_list::Out;

#[derive(Default)]
pub(super) struct ThreadsPopup {
    open: bool,
    /// The box as drawn.
    rect: Rect,
}

impl App {
    /// The popup is open: its list has every key and click.
    pub(super) fn threads_popup_open(&self) -> bool {
        self.thread_list.popup.open
    }

    /// The popup on screen, its list with the keys (its actions, a filter).
    pub(super) fn open_threads_popup(&mut self) {
        if !self.threads_popup_open() {
            self.refresh_threads();
            self.thread_list.popup.open = true;
        }

        self.thread_list.tlist.focus = crate::features::thread_list::Focus::List;
    }

    pub(super) fn close_threads_popup(&mut self) {
        if !self.threads_popup_open() {
            return;
        }

        self.thread_list.popup = ThreadsPopup::default();
        self.thread_list.tlist.put_away();
        self.thread_list.tlist.drop_empty_filter();
    }

    pub(super) fn toggle_threads_popup(&mut self) {
        // a dialog keeps the keys
        if self.overlays.modal.is_some() || self.thread_list.tlist.editing() {
            return;
        }

        if self.threads_popup_open() {
            self.close_threads_popup();
        } else {
            self.open_threads_popup();
        }
    }

    pub(super) fn draw_threads_popup(&mut self, frame: &mut Frame) {
        if !self.threads_popup_open() {
            return;
        }

        let tick = crate::domain::motion::frame(crate::engine::now_ms().into(), crate::ui::thread_card::WAVE_MS);

        self.thread_list.popup.rect = self.thread_list.tlist.draw_popup(frame, tick);

        // worktrees / claude: this screen's rows in the list's place
        if !self.thread_list.tlist.view.cards() {
            let rows = self.thread_list.tlist.list;

            self.draw_threads(frame, rows);
            self.thread_list
                .threads_fx
                .apply(frame, rows, self.thread_list.threads_version);
        }
    }

    /// A key while the popup is open: esc, tab close it; ctrl+. on a row of the views worktrees /
    /// claude: its actions; a letter the list leaves: its command (`commands_threads`). True: the
    /// key was the popup's.
    pub(super) fn threads_popup_key(&mut self, key: KeyEvent) -> bool {
        if !self.threads_popup_open() || self.overlays.modal.is_some() {
            return false;
        }

        let list = &mut self.thread_list.tlist;
        let free = !list.modal();

        // a main tab: the header's key (`key_tabs`)
        if free && crate::features::code::tab_key(&key, super::MAIN_TABS.len()).is_some() {
            return false;
        }

        let tab = free && matches!(key.code, KeyCode::Tab | KeyCode::BackTab);
        let esc = free && key.code == KeyCode::Esc;
        if esc && list.clear_on_esc() {
            return true;
        }

        if tab || esc {
            self.close_threads_popup();
            return true;
        }

        match self.threads_list_key(key) {
            Out::Pass if crate::ui::context_menu::is_key(&key) => self.open_ctx(),
            Out::Pass => super::list_input::threads_other_key(self, key),
            out => self.threads_out(&out),
        }

        true
    }

    /// What the thread list asks of this screen.
    pub(super) fn threads_out(&mut self, out: &Out) {
        match out {
            Out::Open(card) => self.open_card(card),
            Out::Pass | Out::None | Out::Home => {}
        }
    }

    /// True: the event was the popup's (all are while it is open). A click beside it closes it.
    pub(super) fn threads_popup_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        if !self.threads_popup_open() || self.overlays.modal.is_some() {
            return false;
        }

        let beside = !self.thread_list.popup.rect.contains(at);

        if matches!(event.kind, MouseEventKind::Down(_)) && beside && !self.thread_list.tlist.modal() {
            self.close_threads_popup();
        } else {
            super::mouse_lists::mouse_thread_list_view(self, event, at);
        }

        true
    }
}
