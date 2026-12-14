use super::{Action, Menu, MouseButton, MouseEvent, MouseEventKind, Position};

impl Menu {
    /// A click: a row runs (agents: selects; remove needs enter). Outside: close.
    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Action {
        let at = Position::new(event.column, event.row);

        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if !self.layout.frame.contains(at) => return Action::Close,
            MouseEventKind::Down(MouseButton::Left) => return self.click(at),
            MouseEventKind::ScrollDown => self.qcursor = (self.qcursor + 1).min(self.items.len().saturating_sub(1)),
            MouseEventKind::ScrollUp => self.qcursor = self.qcursor.saturating_sub(1),
            _ => {}
        }

        Action::None
    }

    fn click(&mut self, at: Position) -> Action {
        let Some(&(_, i)) = self.layout.rows.iter().find(|(rect, _)| rect.contains(at)) else {
            return Action::None;
        };

        self.qcursor = i;
        self.run_item(i)
    }
}
