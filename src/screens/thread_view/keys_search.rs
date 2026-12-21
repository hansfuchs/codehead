use super::{KeyEvent, MouseEvent, MouseEventKind, View};
use crate::features::chat::chat_search::Act;

impl View {
    pub(super) fn key_search(&mut self, key: KeyEvent) -> Option<bool> {
        let filter = crate::ui::textarea::is_filter_key(&key);

        if filter && (!self.side_view() || (self.layout.wide_split && self.panes.prompt_focus)) {
            open_chat_search(self);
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

fn open_chat_search(view: &mut View) {
    view.sequence_bars
        .iter_mut()
        .for_each(crate::features::sequences::sequence_bar::SequenceBar::close);
    view.find.open();
    view.find_to = view.find.current();
    view.stream.dirty = true;
}
