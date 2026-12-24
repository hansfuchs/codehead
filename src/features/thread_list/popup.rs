use super::{Focus, Frame, Mode, Rect, ThreadList};

/// Columns of the box at most: the status tabs and the hint right of them.
const WIDTH: u16 = 110;

impl ThreadList {
    /// The list in a box over the screen; returns the box.
    pub(crate) fn draw_popup(&mut self, frame: &mut Frame, tick: usize) -> Rect {
        let screen = frame.area();
        let width = screen.width.saturating_sub(4).min(WIDTH);
        let rect = Rect {
            x: screen.x + (screen.width - width) / 2,
            y: screen.y + 1,
            width,
            height: screen.height.saturating_sub(2),
        };
        let inner = crate::ui::dropdown::frame(
            frame,
            rect,
            "threads",
            "enter: open · ↑: filters · esc: close",
            crate::ui::dropdown::FrameState {
                up: false,
                down: false,
                active: true,
            },
        );

        let list = Rect {
            x: inner.x + 1,
            width: inner.width.saturating_sub(2),
            ..inner
        };

        self.draw(frame, list, tick);

        rect
    }

    /// TEXT pasted into the edit form, or while the filter has the keys (a thread's popup: typing filters).
    pub(crate) fn paste(&mut self, text: &str) {
        if let Some(form) = self.form.as_mut() {
            form.paste(text);
            return;
        }

        if !self.filtering && (self.mode == Mode::Manage || self.modal()) {
            return;
        }

        self.focus = Focus::List;
        self.filter.insert(text);
        self.cursor = 0;
    }

    /// esc over the list: the typed filter goes first, then the picks. False: 0 left to clear.
    pub(crate) fn clear_on_esc(&mut self) -> bool {
        if !self.filter.text().is_empty() {
            self.filter.set_text("");
            self.cursor = 0;
            return true;
        }

        let picked = !self.sel.is_empty();

        self.sel.clear();

        picked
    }
}
