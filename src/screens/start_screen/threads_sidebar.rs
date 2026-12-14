//! The threads sidebar of the start screen: the thread list left of every tab (ctrl+p: on /
//! off, the thread view's flag). The threads tab: the list is always the sidebar, the chat of
//! the thread under the cursor right of it.

use super::{
    App, Frame, KeyCode, KeyEvent, Line, MouseEvent, MouseEventKind, Paragraph, Position, Rect, Screen, Tab, Wrap,
    theme,
};
use crate::features::thread_list::Out;

/// The content keeps this many columns at least right of the sidebar.
const CONTENT_MIN: u16 = 60;
/// The tail of a thread's log the chat preview reads (the last turns).
const CHAT_BYTES: u64 = 512 * 1024;

#[derive(Default)]
pub(super) struct ThreadsSidebar {
    /// The sidebar as drawn (0 width: off).
    pub(super) rect: Rect,
    /// The list has the keys (ctrl+p, a click on it; esc, tab or a click out of it: the tab's
    /// content again). The threads tab: the list has them always.
    pub(super) keys: bool,
}

impl ThreadsSidebar {
    pub(super) fn shown(&self) -> bool {
        self.rect.width > 0
    }
}

impl App {
    fn threads_tab(&self) -> bool {
        self.compose.screen == Screen::Pick && self.tab == Tab::Threads
    }

    /// The threads tab shows the sidebar over a hidden one: leaving the tab hides it again.
    fn threads_sidebar_on(&self, area: Rect) -> bool {
        let fits = area.width >= crate::ui::sidebar::width(area.width) + 1 + CONTENT_MIN;

        // the agent form: a screen of its own, 0 sidebar
        let agent_form = matches!(self.overlays.modal, Some(super::Modal::Agent(_)));

        fits && !agent_form && (self.threads_tab() || !crate::ui::sidebar::hidden())
    }

    /// The sidebar in its columns of AREA: AREA right of it (0 sidebar: AREA).
    pub(super) fn draw_threads_sidebar(&mut self, frame: &mut Frame, area: Rect) -> Rect {
        let on = self.threads_sidebar_on(area);
        let sidebar = &mut self.thread_list.sidebar;

        if !on {
            sidebar.rect = Rect::default();
            sidebar.keys = false;
            return area;
        }

        // 0 divider: the sidebar's solid bg ends 1 empty column left of the content
        let width = crate::ui::sidebar::width(area.width);
        let rect = Rect { width, ..area };

        sidebar.rect = rect;

        // the threads tab's list: its clicks (`mouse_thread_list`)
        if self.threads_tab() {
            self.preview.regions.list = rect;
        }

        super::draw::draw_thread_list(self, frame, rect);
        theme::fill(frame.buffer_mut(), rect, theme::section());

        Rect {
            x: area.x + width + 1,
            width: area.width - width - 1,
            ..area
        }
    }

    /// ctrl+p: the sidebar on / off (the threads tab: 0, the list is the tab). On: its list
    /// takes the keys; off: the tab's content has them again.
    pub(super) fn toggle_sidebar(&mut self) {
        if self.threads_tab() {
            return;
        }

        crate::ui::sidebar::toggle();
        self.thread_list.sidebar.keys = !crate::ui::sidebar::hidden();

        if self.thread_list.sidebar.keys {
            self.tabs_focus = false;
            self.refresh_threads();
        }
    }

    /// A key while the sidebar's list has the keys (not on the threads tab: there the tab's
    /// keys are the list's): esc, tab give the keys back. True: the key was the sidebar's.
    pub(super) fn threads_sidebar_key(&mut self, key: KeyEvent) -> bool {
        let sidebar = &self.thread_list.sidebar;
        if !sidebar.keys || !sidebar.shown() || self.threads_tab() {
            return false;
        }

        let list = &self.thread_list.tlist;
        let back =
            matches!(key.code, KeyCode::Tab | KeyCode::BackTab) || (key.code == KeyCode::Esc && list.sel.is_empty());

        if back && !list.modal() {
            self.thread_list.sidebar.keys = false;
            return true;
        }

        match self.threads_list_key(key) {
            Out::Open(card) => self.open_card(&card),
            Out::Up => {
                self.thread_list.sidebar.keys = false;
                self.tabs_focus = true;
            }
            Out::None | Out::Home | Out::Pass => {}
        }

        true
    }

    /// The sidebar's mouse (not the threads tab: its list is the tab's): a click on it gives it
    /// the keys, a click out of it the tab's content. True: the event was the sidebar's.
    pub(super) fn threads_sidebar_mouse(&mut self, event: MouseEvent, at: Position) -> bool {
        let rect = self.thread_list.sidebar.rect;
        let down = matches!(event.kind, MouseEventKind::Down(_));

        if rect.width == 0 || self.threads_tab() {
            return false;
        }

        if down {
            self.thread_list.sidebar.keys = rect.contains(at);
        }

        if !rect.contains(at) {
            return false;
        }

        super::mouse_lists::mouse_thread_list_view(self, event, at, down);

        true
    }

    /// The threads tab right of the sidebar: the chat of the card under the cursor (its last
    /// rows), else the row's preview (a worktree, a claude session).
    pub(super) fn draw_thread_chat(&mut self, frame: &mut Frame, area: Rect) {
        let inner = Rect {
            x: area.x + 1,
            width: area.width.saturating_sub(1),
            ..area
        };

        self.preview.regions.preview = inner;

        let id = self
            .thread_list
            .tlist
            .current()
            .filter(|_| self.thread_list.tlist.view.cards())
            .map(|card| card.id.clone());

        let Some(id) = id else {
            let (_, lines, _) = self.preview_content(inner, false);
            let max = (lines.len() as u16).saturating_sub(inner.height);

            self.preview.pscroll = self.preview.pscroll.min(max);
            frame.render_widget(
                Paragraph::new(lines)
                    .scroll((self.preview.pscroll, 0))
                    .wrap(Wrap { trim: false }),
                inner,
            );
            return;
        };

        let lines = self.chat_lines(&id, inner.width);
        let first = lines.len().saturating_sub(usize::from(inner.height));

        frame.render_widget(Paragraph::new(lines[first..].to_vec()), inner);
    }

    /// The chat rows of thread ID at WIDTH: read off the UI thread (again each 5 s: a live
    /// thread grows), "…" until the 1st read is in.
    fn chat_lines(&mut self, id: &str, width: u16) -> Vec<Line<'static>> {
        let key = format!("chat:{id}:{width}");
        let colors: crate::features::chat::Colors = self
            .agent_list
            .agents
            .iter()
            .map(|agent| (agent.name.clone(), crate::domain::agents::color(agent.color.as_deref())))
            .collect();
        let thread = id.to_string();

        self.thread_list
            .detail_reads
            .request(key.clone(), move || chat_rows(&thread, width, &colors));

        self.thread_list
            .tpreview
            .get(&key)
            .cloned()
            .unwrap_or_else(|| vec![Line::styled("…", theme::muted())])
    }
}

/// The chat of thread ID as the thread view draws it (all folded), at WIDTH.
fn chat_rows(id: &str, width: u16, colors: &crate::features::chat::Colors) -> Vec<Line<'static>> {
    use crate::features::chat::{self, Fold, Thoughts};

    let mut thread = chat::Thread::default();

    for event in crate::engine::store::events_tail(id, CHAT_BYTES) {
        thread.push(&event);
    }

    let none = std::collections::HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
    };
    let drawn = chat::draw_reusing(
        &thread,
        (crate::infra::config::messages(), width),
        colors,
        &[],
        &fold,
        &chat::ask::Picker::default(),
        chat::Drawn::default(),
    );

    drawn.rows.into_iter().map(|row| row.line).collect()
}
