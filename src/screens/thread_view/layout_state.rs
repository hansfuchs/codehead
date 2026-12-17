use super::{Pane, Rect, SHORT_ROWS};

pub(super) struct LayoutState {
    pub(super) bar_rects: Vec<(Rect, Pane)>,
    /// The notifications in the view bar.
    pub(super) badge_rect: Rect,
    /// The changes view with the chat right of it (wide terminals; ctrl+. → \ toggles); the view's area.
    pub(super) split: bool,
    /// The view follows the width (changes + chat when wide, chat when narrow) until the owner
    /// picks a view.
    pub(super) auto_pane: bool,
    /// The last draw had the changes + chat side by side.
    pub(super) wide_split: bool,
    /// Rows of the screen at the last draw.
    pub(super) screen_rows: u16,
    /// Columns right of the sidebar at the last draw.
    pub(super) columns: u16,
    pub(super) view_rect: Rect,
    pub(super) input_rect: Rect,
    pub(super) hint_rect: Rect,
    pub(super) stream_rect: Rect,
}

impl LayoutState {
    pub(super) fn new() -> Self {
        Self {
            bar_rects: Vec::new(),
            badge_rect: Rect::default(),
            split: true,
            auto_pane: true,
            wide_split: false,
            screen_rows: u16::MAX,
            columns: u16::MAX,
            view_rect: Rect::default(),
            input_rect: Rect::default(),
            hint_rect: Rect::default(),
            stream_rect: Rect::default(),
        }
    }
}

impl LayoutState {
    /// A screen under `SHORT_ROWS` rows.
    pub(super) fn short(&self) -> bool {
        self.screen_rows < SHORT_ROWS
    }
}
