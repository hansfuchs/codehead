use super::{DOUBLE_ESC, Exit, Instant, KeyCode, KeyEvent, Pane, Region, View};

impl View {
    pub(super) fn key_escape(&mut self, key: KeyEvent) -> Option<bool> {
        match key.code {
            KeyCode::Esc if self.disarm_choice() => return Some(false),
            // on another tab 0 box is on screen: esc does what it does there
            KeyCode::Esc if self.cost_box.expanded && self.cost_box.rect.width > 0 => {
                self.cost_box.toggle();
                return Some(false);
            }
            KeyCode::Esc if self.escape_leaves_prompt() => return Some(self.leave_prompt()),
            KeyCode::Esc => {
                return Some(press_escape(self));
            }

            _ => {}
        }

        None
    }

    /// True: the view ends.
    fn leave_prompt(&mut self) -> bool {
        if self.panes.pane == Pane::Code {
            self.set_region(Region::View);
            return self.escaped_twice();
        }

        self.panes.prompt_focus = false;

        false
    }

    /// An esc was pressed. True: the 2nd within `DOUBLE_ESC`, the view ends.
    pub(super) fn escaped_twice(&mut self) -> bool {
        if self.keys.last_esc.is_some_and(|at| at.elapsed() < DOUBLE_ESC) {
            self.keys.esc_interrupt = None;
            self.exit = Exit::Back;
            return true;
        }

        self.keys.last_esc = Some(Instant::now());

        false
    }

    /// A turn runs or a message waits for one: esc interrupts.
    fn turn_open(&self) -> bool {
        !self.thread.busy.is_empty() || self.prompt.queued.is_some()
    }

    /// Esc in the prompt brings the keys back to the side view.
    fn escape_leaves_prompt(&self) -> bool {
        self.side_view() && self.panes.prompt_focus && !self.escape_interrupts()
    }

    /// Beside a view, esc is the chat's first: back to its end, an interrupt.
    pub(super) fn escape_interrupts(&self) -> bool {
        self.layout.wide_split && (self.turn_open() || self.stream.back > 0)
    }

    /// What esc in the prompt does now, where the owner would not guess it (the footer).
    pub(super) fn escape_hint(&self) -> Option<&'static str> {
        (self.turn_open() && self.stream.back == 0 && !self.escape_leaves_prompt()).then_some("esc: interrupt")
    }
}

fn press_escape(view: &mut View) -> bool {
    if view.escaped_twice() {
        return true;
    }

    if view.selection.sel.take().is_some() {
    } else if view.stream.back > 0 || view.stream.sections.hold {
        view.stream.go_live();
    } else if view.turn_open() {
        // a 2nd Esc within DOUBLE_ESC means back: the interrupt waits for it
        view.keys.esc_interrupt = Some(Instant::now());
    }

    false
}
