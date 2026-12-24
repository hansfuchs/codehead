//! The threads key: the thread list in a box over the view, its filters on top.

use super::{Exit, Frame, KeyCode, KeyEvent, MouseEvent, MouseEventKind, Position, Rect, View};
use crate::features::thread_list::{Mode, Out, ThreadList};
use crate::ui::thread_card::Card;

#[derive(Default)]
pub(super) struct ThreadsOverlay {
    /// Made on its 1st use; its cards stay after a close: 0 wait on the next open.
    pub(super) list: Option<ThreadList>,
    open: bool,
    /// The box as drawn.
    rect: Rect,
}

impl ThreadsOverlay {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }

    /// The thread list of thread ID.
    pub(super) fn list_of(&mut self, id: &str) -> &mut ThreadList {
        self.list
            .get_or_insert_with(|| ThreadList::new(Mode::Switch, Some(id.to_string()), None, Vec::new()))
    }

    /// The list of the open box.
    pub(super) fn open_list(&mut self) -> Option<&mut ThreadList> {
        self.list.as_mut().filter(|_| self.open)
    }

    fn close(&mut self) {
        self.open = false;
        self.rect = Rect::default();
    }
}

impl View {
    pub(super) fn open_threads_overlay(&mut self) {
        // a fresh list: the filters of this thread, 0 marks of the last time
        if !self.threads_overlay.list.as_ref().is_some_and(ThreadList::at_work) {
            let cards = self.threads_overlay.list.take().map(|list| list.cards);
            let mut list = ThreadList::new(Mode::Switch, Some(self.id.clone()), None, cards.unwrap_or_default());

            list.roster = self.agents.roster.iter().map(|agent| agent.name.clone()).collect();

            self.threads_overlay.list = Some(list);
        }

        self.threads_overlay.open = true;
        self.agents.agents_focus = None;
        self.stream.cursor = None;
        self.ctx = None;
        self.stream.dirty = true;
    }

    /// The ends of the list's jobs, its box open or not; closed, a toast says how one ended. True: a change.
    pub(super) fn poll_threads_overlay(&mut self) -> bool {
        let open = self.threads_overlay.open;

        let Some(list) = self.threads_overlay.list.as_mut() else {
            return false;
        };
        if !list.poll_jobs() {
            return false;
        }

        let status = list.status().filter(|_| !open).map(String::from);

        if let Some(status) = status {
            self.toast(format!("threads: {status}"));
        }

        true
    }

    /// The list's job archived or deleted this thread: the view ends.
    pub(super) fn thread_went(&mut self) -> bool {
        let went = self.threads_overlay.list.as_mut().is_some_and(ThreadList::take_home);

        if went {
            self.exit = Exit::Back;
        }

        went
    }

    pub(super) fn draw_threads_overlay(&mut self, frame: &mut Frame) {
        if !self.threads_overlay.is_open() {
            return;
        }

        let tick = self.tick();
        let rect = self.threads_overlay.list_of(&self.id).draw_popup(frame, tick);

        self.threads_overlay.rect = rect;
    }

    /// Every key but the quick key goes to the open box. True: the view ends (another thread).
    pub(super) fn key_threads_overlay(&mut self, key: KeyEvent) -> Option<bool> {
        let list = self.threads_overlay.open_list()?;

        self.stream.dirty = true;

        if key.code == KeyCode::Esc && !list.modal() {
            self.threads_overlay.open = list.clear_on_esc();
            return Some(false);
        }

        // the quick key switches: the box goes, the quick modal opens
        if crate::infra::config::is_quick_key(&key) && !list.editing() {
            self.threads_overlay.close();
            return None;
        }

        let out = list.key(key);

        Some(self.threads_overlay_out(out))
    }

    /// True: the event was the box's (all are while it is open).
    pub(super) fn mouse_threads_overlay(&mut self, event: MouseEvent) -> bool {
        let beside = !self
            .threads_overlay
            .rect
            .contains(Position::new(event.column, event.row));

        let Some(list) = self.threads_overlay.open_list() else {
            return false;
        };

        self.stream.dirty = true;

        if matches!(event.kind, MouseEventKind::Down(_)) && beside && !list.modal() {
            self.threads_overlay.close();
            return true;
        }

        let out = list.mouse(event);

        self.mouse_exit = self.threads_overlay_out(out);

        true
    }

    /// What the list's OUT means for the view. True: the view ends (another thread, the start screen).
    fn threads_overlay_out(&mut self, out: Out) -> bool {
        match out {
            // the thread in view picked: the box has done its job
            Out::Open(card) => {
                self.threads_overlay.close();
                self.open_thread_card(*card)
            }
            Out::Home => {
                self.exit = Exit::Back;
                true
            }
            Out::None | Out::Pass => false,
        }
    }

    fn open_thread_card(&mut self, card: Card) -> bool {
        if card.id == self.id {
            return false;
        }

        self.exit = Exit::Open {
            id: card.id.clone(),
            dir: card.dir.clone().unwrap_or_else(|| self.cwd.clone()),
            title: card.title,
            note: String::new(),
        };
        true
    }

    /// The threads key opens the box; open: closes it.
    pub(super) fn toggle_threads_overlay(&mut self) {
        // the edit form of a thread keeps the keys
        if self.threads_overlay.open_list().is_some_and(|list| list.editing()) {
            return;
        }

        self.stream.dirty = true;

        if self.threads_overlay.is_open() {
            self.threads_overlay.close();
        } else {
            self.open_threads_overlay();
        }
    }
}
