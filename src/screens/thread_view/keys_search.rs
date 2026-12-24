use super::{KeyEvent, MouseEvent, MouseEventKind, View};
use crate::features::chat::chat_search::Act;

impl View {
    pub(super) fn key_search(&mut self, key: KeyEvent) -> Option<bool> {
        let filter = crate::ui::textarea::is_filter_key(&key);

        if filter && (!self.side_view() || (self.layout.wide_split && self.panes.prompt_focus)) {
            self.open_chat_search();
            return Some(false);
        }

        if filter {
            self.panes.prompt_focus = false;
        }

        if !self.find.focus {
            return None;
        }

        let act = self.find.key(key, &self.thread);

        self.find_act(&act).then_some(false)
    }

    /// A click on the search bar. True: taken.
    pub(super) fn mouse_search(&mut self, event: MouseEvent) -> bool {
        let act = self.find.mouse(event, &self.thread);

        if act != Act::Pass && matches!(event.kind, MouseEventKind::Down(_)) {
            self.set_region(super::Region::Prompt);
            self.find.focus = true;
        }

        self.find_act(&act)
    }

    /// The chat on the screen with the keys: the prompt beside a wide view, else the chat tab.
    pub(super) fn show_chat(&mut self) {
        if self.side_view() && self.layout.wide_split {
            self.panes.prompt_focus = true;
        } else if self.side_view() {
            self.set_pane(super::Pane::Chat);
        }
    }

    pub(super) fn open_chat_search(&mut self) {
        self.sequence_bars
            .iter_mut()
            .for_each(crate::features::sequences::sequence_bar::SequenceBar::close);
        self.find.open();
        self.find_to = self.find.current();
        self.stream.dirty = true;
    }

    /// What the search bar asks for. False: nothing, the event is the view's.
    fn find_act(&mut self, act: &Act) -> bool {
        match act {
            Act::Pass => return false,
            Act::None | Act::Close => self.stream.dirty = true,
            Act::Show(index) => self.find_show(*index),
        }

        true
    }
}
