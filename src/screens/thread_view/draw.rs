use super::{Frame, Pane, Rect, View, theme};
impl View {
    pub(super) fn draw(&mut self, frame: &mut Frame) {
        self.prepare_draw();
        let (top, area, changes_left) = self.draw_bounds(frame);
        let (prompt, activity) = super::draw_layout::layouts(self, area);

        self.layout.stream_rect = activity.stream;
        self.layout.view_rect = activity.stream;
        self.draw_pane(frame, activity.stream, changes_left);
        self.draw_activity(frame, &activity);
        self.draw_bar(frame, top);
        self.draw_prompt_status(frame, prompt.title);
        self.draw_header_cost(frame, prompt.header);
        let commands = self.draw_prompt(frame, prompt.input, prompt.bubble, activity.search);

        self.checks_pane
            .draw(frame, prompt.checks, &self.thread.checks, activity.stream.y);
        let cwd = self.draw_hints(frame, prompt.hint);

        self.draw_footer(frame, prompt.footer);
        self.draw_spawns(frame);

        // the code tab's footer runs under the editor too
        let chat = Rect {
            height: area.height.saturating_sub(u16::from(self.panes.pane == Pane::Code)),
            ..area
        };

        fill_chat_column(frame, chat, changes_left.is_some());
        self.draw_code_floats(frame);
        self.draw_overlays(frame, area, cwd, commands.as_deref());
        theme::backdrop(frame.buffer_mut());
        self.selection.last_frame.clone_from(frame.buffer_mut());
    }
}

/// The wide changes / merge / files view: the chat column right of it (AREA) on the section bg.
fn fill_chat_column(frame: &mut Frame, area: Rect, wide: bool) {
    if !wide {
        return;
    }

    theme::fill(frame.buffer_mut(), area, theme::section());
}
