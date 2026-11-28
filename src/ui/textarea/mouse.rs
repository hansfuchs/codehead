use super::{Duration, Instant, KeyModifiers, MouseButton, MouseEvent, MouseEventKind, Pos, Position, TextArea, clip};

impl TextArea {
    /// Mouse event; false = outside the input (and no drag running).
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> bool {
        let inside = self.area.contains(Position {
            x: event.column,
            y: event.row,
        });

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if inside => mouse_press(event, self),
            MouseEventKind::Drag(MouseButton::Left) if self.drag => self.mouse_branch(event),
            MouseEventKind::Up(MouseButton::Left) if self.drag || inside => self.finish_drag(),
            MouseEventKind::ScrollUp if inside => {
                self.scroll = self.scroll.saturating_sub(3);
                self.follow = false;
                true
            }
            MouseEventKind::ScrollDown if inside => {
                let max = self.vis.len().saturating_sub(self.area.height as usize);

                self.scroll = (self.scroll + 3).min(max);
                self.follow = false;
                true
            }
            _ => false,
        }
    }

    fn finish_drag(&mut self) -> bool {
        self.drag = false;

        if let Some(text) = self.selected_text()
            && clip::copy(&text)
        {
            self.copied = Some(text.chars().count());
        }

        true
    }

    fn mouse_branch(&mut self, event: MouseEvent) -> bool {
        if event.row < self.area.y {
            self.scroll = self.scroll.saturating_sub(1);
        } else if event.row >= self.area.y + self.area.height {
            self.scroll = (self.scroll + 1).min(self.vis.len().saturating_sub(1));
        }

        self.cur = mouse_position(event, self);
        self.follow = true;
        true
    }
}

fn mouse_position(event: MouseEvent, input: &TextArea) -> Pos {
    let y =
        (event.row as isize - input.area.y as isize).clamp(0, input.area.height.saturating_sub(1) as isize) as usize;
    let x = event.column.saturating_sub(input.area.x) as usize;

    input.pos_at(input.scroll + y, x)
}
fn mouse_press(event: MouseEvent, input: &mut TextArea) -> bool {
    let pos = mouse_position(event, input);

    if event.modifiers.contains(KeyModifiers::SHIFT) {
        input.move_to(pos, true);
        return true;
    }

    let clicks = match input.clicks {
        Some((last, last_pos, last_clicks)) if last_pos == pos && last.elapsed() < Duration::from_millis(400) => {
            last_clicks % 3 + 1
        }
        _ => 1,
    };

    input.clicks = Some((Instant::now(), pos, clicks));
    input.last_op = None;
    input.want_x = None;

    match clicks {
        2 => input.select_word(pos),
        3 => {
            input.anchor = Some(Pos { row: pos.row, col: 0 });
            input.cur = Pos {
                row: pos.row,
                col: input.lines[pos.row].len(),
            };
        }
        _ => {
            input.move_to(pos, false);

            if input.range().is_none() {
                input.anchor = Some(pos);
            }
        }
    }

    input.drag = clicks == 1;
    input.follow = true;

    true
}
