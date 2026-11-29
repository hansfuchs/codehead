use super::Rect;

pub(super) struct MiniChatState {
    /// The chat above the prompt in the changes view (0 split): the owner's pick, open or
    /// folded (`t`, a click on its title row). None: open, on a short screen folded.
    pub(super) pick: Option<bool>,
    pub(super) mini_rect: Rect,
}

impl MiniChatState {
    pub(super) fn new() -> Self {
        Self {
            pick: None,
            mini_rect: Rect::default(),
        }
    }

    /// Open on a screen that is SHORT or not.
    pub(super) fn open(&self, short: bool) -> bool {
        self.pick.unwrap_or(!short)
    }

    pub(super) fn toggle(&mut self, short: bool) {
        self.pick = Some(!self.open(short));
    }
}
