//! The threads key in a window with 0 room for the sidebar: the thread list in a box over the
//! view, 1 row per thread. Typing filters, enter opens, esc or a click beside it closes.

use super::{Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Position, Rect, View};
use crate::features::thread_list::{Mode, ThreadList};

/// Columns of the box at most: a title, its status and its age.
const WIDTH: u16 = 110;

#[derive(Default)]
pub(super) struct ThreadsOverlay {
    list: Option<ThreadList>,
    /// The box as drawn.
    rect: Rect,
}

impl ThreadsOverlay {
    pub(super) fn is_open(&self) -> bool {
        self.list.is_some()
    }

    fn close(&mut self) {
        self.list = None;
        self.rect = Rect::default();
    }
}

impl View {
    pub(super) fn open_threads_overlay(&mut self) {
        // the sidebar's cards, if it was on screen before: 0 wait for the first read
        let cards = self.sidebar.list.as_ref().map(|list| list.cards.clone());
        let mut list = ThreadList::new(Mode::Switch, Some(self.id.clone()), None, cards.unwrap_or_default()).in_lines();

        list.roster = self.agents.roster.iter().map(|agent| agent.name.clone()).collect();

        self.threads_overlay.list = Some(list);
    }

    pub(super) fn draw_threads_overlay(&mut self, frame: &mut Frame) {
        let tick = self.tick();
        let overlay = &mut self.threads_overlay;
        let Some(list) = overlay.list.as_mut() else {
            return;
        };

        let screen = frame.area();
        let width = screen.width.saturating_sub(4).min(WIDTH);
        let rect = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: screen.y + 1,
            width,
            height: screen.height.saturating_sub(2),
        };
        let next = crate::infra::config::next_key().label;
        let note = format!("enter: open · {next}: next that waits · esc: close");
        let inner = crate::ui::dropdown::frame(
            frame,
            rect,
            "threads",
            &note,
            crate::ui::dropdown::FrameState {
                up: false,
                down: false,
                active: true,
            },
        );

        overlay.rect = rect;
        list.draw(
            frame,
            Rect {
                x: inner.x + 1,
                width: inner.width.saturating_sub(2),
                ..inner
            },
            tick,
        );
    }

    /// Every key goes to the open box. True: the view ends (another thread).
    pub(super) fn key_threads_overlay(&mut self, key: KeyEvent) -> Option<bool> {
        let list = self.threads_overlay.list.as_mut()?;

        self.stream.dirty = true;

        if key.code == KeyCode::Esc && !list.holds_esc() {
            self.threads_overlay.close();
            return Some(false);
        }

        let out = list.key(key);

        Some(self.threads_overlay_out(out))
    }

    /// True: the event was the box's (all are while it is open).
    pub(super) fn mouse_threads_overlay(&mut self, event: MouseEvent) -> bool {
        let Some(list) = self.threads_overlay.list.as_mut() else {
            return false;
        };

        let beside = !self
            .threads_overlay
            .rect
            .contains(Position::new(event.column, event.row));

        self.stream.dirty = true;

        if matches!(event.kind, MouseEventKind::Down(_)) && beside && !list.modal() {
            self.threads_overlay.close();
            return true;
        }

        let out = list.mouse(event);

        self.mouse_exit = self.threads_overlay_out(out);

        true
    }

    fn threads_overlay_out(&mut self, out: crate::features::thread_list::Out) -> bool {
        // the thread in view picked: the box has done its job
        if matches!(out, crate::features::thread_list::Out::Open(_)) {
            self.threads_overlay.close();
        }

        self.sidebar_out(out)
    }

    /// The threads key closes the open box.
    pub(super) fn close_threads_overlay(&mut self) -> bool {
        let open = self.threads_overlay.is_open();

        self.threads_overlay.close();

        open
    }

    /// The next-thread key. True: the view ends (another thread).
    pub(super) fn open_next_thread(&mut self) -> bool {
        self.stream.dirty = true;

        let Some(card) = self.sidebar.list_of(&self.id).next_that_waits() else {
            self.toast(crate::features::thread_list::NONE_WAITS);
            return false;
        };

        self.open_sidebar_thread(card)
    }
}
