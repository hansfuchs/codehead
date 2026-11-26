use super::{Instant, Rect};
use crate::features::cost::Snap;

/// The tokens box: its numbers, compact or expanded (ctrl+o / ⌘o / a click), the expanded box's
/// scroll.
pub(super) struct CostBox {
    pub(super) snap: Option<Snap>,
    pub(super) read_at: Instant,
    pub(super) expanded: bool,
    pub(super) scroll: u16,
    /// The box as drawn: a click in it toggles.
    pub(super) rect: Rect,
    /// Expanded: the compact box's place and the top it grows to, for the draw after the prompt.
    pub(super) anchor: Option<(Rect, u16)>,
}

impl CostBox {
    pub(super) fn new() -> Self {
        Self {
            snap: None,
            read_at: Instant::now()
                .checked_sub(std::time::Duration::from_secs(60))
                .unwrap_or_else(Instant::now),
            expanded: false,
            scroll: 0,
            rect: Rect::default(),
            anchor: None,
        }
    }

    /// Compact ↔ expanded; expanded: from its top.
    pub(super) fn toggle(&mut self) {
        self.expanded = !self.expanded;
        self.scroll = 0;
    }
}
