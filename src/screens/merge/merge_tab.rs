//! The start screen's merge tab: the owner's pull requests, the open one right of the list, a prompt below it.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::text::Line;
use ratatui::widgets::Paragraph;

use crate::infra::gh::PrRef;
use crate::screens::merge::pr_list::{Pick, PrList};
use crate::screens::merge::{Act, Merge};
use crate::ui::textarea::{Outcome, TextArea};
use crate::ui::theme;

/// What the start screen does.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Out {
    None,
    Toast(String),
    /// The new-thread view with this task.
    Compose(String),
    /// Esc: back from a PR to the list.
    Back,
}

/// Columns of the list as a sidebar: every scope of the scope line fits.
pub(super) const SIDE_WIDTH: u16 = crate::ui::sidebar::WIDTH;
/// Columns from which the list stays left of the PR.
pub(super) const SIDE_MIN: u16 = 130;

pub(super) const PICKER_HINTS: &str = "←→: day · ↑↓: week · < >: year · enter: pick · t: today · ⌫: any · esc: close ";

/// The list as a sidebar left of the PR.
#[derive(Default)]
pub(super) struct Side {
    /// As drawn (0 width: off, the list or the PR takes the tab).
    pub(super) rect: Rect,
    /// The list has the keys (else the PR right of it).
    pub(super) keys: bool,
}

/// AREA as the sidebar and the PR right of it. 0 divider: the sidebar's bg ends 1 empty column before the PR.
pub(super) fn side_rects(area: Rect) -> (Rect, Rect) {
    let side = Rect {
        width: SIDE_WIDTH,
        ..area
    };
    let right = Rect {
        x: area.x + SIDE_WIDTH + 1,
        width: area.width - SIDE_WIDTH - 1,
        ..area
    };

    (side, right)
}

pub(crate) struct MergeTab {
    pub list: PrList,
    detail: Option<Merge>,
    /// The PR view after esc: a save on its way still says how it ended, a typed text stays.
    parked: Option<Merge>,
    input: TextArea,
    pub(crate) input_focus: bool,
    input_rect: Rect,
    side: Side,
}

impl Default for MergeTab {
    fn default() -> Self {
        let mut input = TextArea::new(
            false,
            "tell an agent what to do with this pull request: ctrl+enter opens the new tab",
        );

        input.style = Some(theme::text());
        MergeTab {
            list: PrList::default(),
            detail: None,
            parked: None,
            input,
            input_focus: false,
            input_rect: Rect::default(),
            side: Side {
                keys: true,
                ..Side::default()
            },
        }
    }
}

impl MergeTab {
    /// The tab shows: the list read (cache, stale: GitHub), its PR rows with the keys.
    pub(crate) fn ensure(&mut self) {
        self.list.ensure();
        self.focus_list();
    }

    /// Show PR (the menu picked 1 without a thread).
    pub(crate) fn open(&mut self, pr: &PrRef) {
        self.show(pr);
        self.input_focus = false;
        self.side.keys = false;
    }

    /// PR in the 1 PR view of the tab.
    fn show(&mut self, pr: &PrRef) {
        let view = self.detail.take().or_else(|| self.parked.take());
        let mut detail = view.unwrap_or_else(|| Merge::one(pr.clone()));

        detail.close_menus();
        detail.show(pr);
        self.detail = Some(detail);
    }

    /// The list has the keys: 0 PR open, or the sidebar took them.
    fn list_keys(&self) -> bool {
        self.detail.is_none() || (self.side.rect.width > 0 && self.side.keys)
    }

    /// esc leaves the open PR or closes the list's date picker; else esc is the start screen's.
    pub(crate) fn holds_esc(&self) -> bool {
        !self.list_keys() || self.list.picking()
    }

    /// The open PR's dropdown closes (tab moves the focus on).
    pub(crate) fn close_menus(&mut self) {
        if let Some(detail) = self.detail.as_mut() {
            detail.close_menus();
        }
    }

    pub(crate) fn is_detail(&self) -> bool {
        self.detail.is_some()
    }

    /// The list is a sidebar left of an open PR: 2 regions for tab, the list and the PR.
    pub(crate) fn split(&self) -> bool {
        self.detail.is_some() && self.side.rect.width > 0
    }

    /// The sidebar shows and the PR right of it has the keys.
    pub(crate) fn request_keys(&self) -> bool {
        self.split() && !self.side.keys
    }

    /// The open PR's menu (ctrl+.), while the PR has the keys.
    pub(crate) fn ctx_items(
        &mut self,
    ) -> Option<(String, Vec<crate::ui::context_menu::Item<crate::ui::context_menu::Act>>)> {
        if self.list_keys() || self.input_focus {
            return None;
        }

        self.detail.as_mut().map(Merge::ctx_items)
    }

    /// A row of that menu.
    pub(crate) fn ctx_run(&mut self, act: crate::ui::context_menu::Act) -> Out {
        use crate::ui::context_menu::Act as ContextAct;

        match (act, self.detail.as_mut()) {
            (ContextAct::Key(key), _) => self.key(key),
            (ContextAct::Cmd(command), Some(detail)) => Self::act(detail.ctx_cmd(command)),
            _ => Out::None,
        }
    }

    /// Tab: the keys to the sidebar's LIST, or to the PR right of it.
    pub(crate) fn hand_keys(&mut self, list: bool) {
        if self.split() {
            self.side.keys = list;
        }
    }

    /// Keys typed into an input (the start screen's letter keys stay off).
    pub(crate) fn typing(&self) -> bool {
        self.input_focus || self.list.picking() || self.detail.as_ref().is_some_and(super::Merge::typing)
    }

    /// A read of the PR list, or of the PR open in the tab, is on its way.
    pub(crate) fn reading(&self) -> bool {
        self.list.reading() || self.detail.as_ref().is_some_and(super::Merge::reading)
    }

    /// True: a redraw is due.
    pub(crate) fn poll(&mut self) -> bool {
        let mut dirty = self.list.poll();

        if let Some(detail) = self.detail.as_mut() {
            dirty |= detail.poll(true);
        }

        if let Some(parked) = self.parked.as_mut() {
            dirty |= parked.poll(false);
        }

        dirty
    }

    fn task(&self, text: &str) -> String {
        let ctx = self.detail.as_ref().and_then(super::Merge::context).unwrap_or_default();

        if ctx.is_empty() {
            text.to_string()
        } else {
            format!("{text}\n\n{ctx}")
        }
    }

    fn act(act: Act) -> Out {
        match act {
            Act::None | Act::Step(_) => Out::None,
            Act::Toast(toast) => Out::Toast(toast),
            Act::Open(..) => Out::Toast("0 thread: 0 checkout to open".into()),
            Act::Prompt(prompt) => Out::Compose(prompt),
        }
    }

    /// What the list picked: a PR opens (it has the keys).
    fn take(&mut self, pick: Pick) -> Out {
        match pick {
            Pick::Open(entry) => {
                self.open(&entry.item.pr);
                Out::None
            }
            Pick::Toast(toast) => Out::Toast(toast),
            Pick::None => Out::None,
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Out {
        dispatch_tab_key(self, key)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Out {
        dispatch_tab_mouse(self, event)
    }

    /// The list shows, its 1st filter line has the keys (↑ leaves the tab's content).
    pub(crate) fn list_at_top(&self) -> bool {
        self.list_keys() && !self.input_focus && self.list.at_top() && !self.list.picking()
    }

    /// The list's PR rows get the keys (the tab row hands them over).
    pub(crate) fn focus_list(&mut self) {
        if self.detail.is_none() || self.side.rect.width > 0 {
            self.side.keys = true;
            self.list.focus_rows();
        }
    }

    pub(crate) fn hints(&self) -> String {
        match &self.detail {
            Some(_) if self.input_focus => {
                "ctrl+enter: new thread with this task · esc: back to the pull request ".into()
            }
            Some(detail) if self.request_keys() || !self.list_keys() => format!("{}· esc: the list ", detail.hints()),
            _ if self.list.picking() => PICKER_HINTS.into(),
            _ => "←→: filter · ↑↓: filter lines, PRs · enter: open, pick a date · r: read again ".into(),
        }
    }

    /// FOCUSED: the tab's content has the keys (else the start screen's tab row has them).
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let wide = area.width >= SIDE_MIN;

        self.list.narrow = wide;

        // the PR of the cursor opens, so the side is never empty; the list keeps the keys
        if let (true, None, Some(pr)) = (wide, &self.detail, self.list.picked()) {
            self.show(&pr);
        }

        self.list.opened = self.detail.as_ref().and_then(|detail| detail.current().cloned());
        self.side.rect = Rect::default();

        if !wide {
            match self.detail {
                Some(_) => self.draw_request(frame, area, focused),
                None => self.list.draw(frame, area, focused),
            }

            return;
        }

        let (side, right) = side_rects(area);

        self.side.rect = side;
        let list_on = focused && self.list_keys() && !self.input_focus;

        self.list.draw(frame, side, list_on);
        theme::fill(frame.buffer_mut(), self.side.rect, theme::section());
        self.draw_request(frame, right, focused && !list_on);
    }

    /// The open PR over its prompt (0 PR open: what opens one).
    fn draw_request(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        let Some(detail) = self.detail.as_mut() else {
            let hint = Line::styled(" 0 pull requests open · enter / a click on one: open", theme::muted());

            self.input_rect = Rect::default();
            frame.render_widget(Paragraph::new(hint), area);
            return;
        };

        // the prompt's box ends where the 2 panes of a wide PR end (the comments' right edge)
        let panes = 2 * super::overview::MAX_WIDTH as u16 + super::draw_helpers::PANE_GAP;
        let width = area.width.saturating_sub(2).min(panes);
        let rows = (self.input.rows_for(width.saturating_sub(2)) as u16).clamp(1, 6);
        let input_height = rows + 2;
        let top = Rect {
            height: area.height.saturating_sub(input_height + 1),
            ..area
        };

        detail.draw(frame, top, focused && !self.input_focus);
        let input_area = Rect {
            x: area.x + 1,
            y: top.bottom() + 1,
            width,
            height: input_height.min(area.height),
        };

        let edge = if self.input_focus {
            theme::accent()
        } else {
            theme::muted()
        };

        let inner = super::views::input_box(frame, input_area, " prompt · tab", edge);

        self.input.render(frame, inner, self.input_focus);
        theme::fill(frame.buffer_mut(), input_area, theme::section());
        self.input_rect = inner;
    }

    /// A note of the PR view (an edit done), once.
    pub(crate) fn take_note(&mut self) -> Option<String> {
        let mut views = self.detail.iter_mut().chain(&mut self.parked);

        views.find_map(|view| view.note.take())
    }
}

#[cfg(test)]
#[path = "merge_tab_tests.rs"]
mod tests;

fn dispatch_tab_key(tab: &mut MergeTab, key: KeyEvent) -> Out {
    let ctrl = key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);

    if tab.input_focus && tab.detail.is_some() {
        return dispatch_prompt_key(tab, key, ctrl);
    }

    if tab.list_keys() {
        let pick = tab.list.key(key);

        return tab.take(pick);
    }

    let Some(detail) = tab.detail.as_mut() else {
        return Out::None;
    };

    if key.code == KeyCode::Esc && !detail.takes_esc() {
        // the sidebar: the PR stays, the list has the keys again
        if tab.side.rect.width > 0 {
            tab.side.keys = true;
            return Out::None;
        }

        tab.parked = tab.detail.take();
        return Out::Back;
    }

    let act = detail.key(key);

    // [ ]: the PR a row up / down the list opens, the keys stay with the PR
    if let Act::Step(delta) = act {
        if let Some(pr) = tab.list.step(delta) {
            tab.open(&pr);
        }

        return Out::None;
    }

    MergeTab::act(act)
}

fn dispatch_prompt_key(tab: &mut MergeTab, key: KeyEvent, ctrl: bool) -> Out {
    match key.code {
        // esc: back to the pull request (tab: the next region, the start screen's)
        KeyCode::Esc => tab.input_focus = false,
        KeyCode::Enter if ctrl => {
            let text = tab.input.text();
            if text.trim().is_empty() {
                return Out::Toast("0 text".into());
            }

            tab.input.set_text("");
            tab.input_focus = false;
            return Out::Compose(tab.task(text.trim()));
        }
        _ => {
            if let Outcome::Ignored = tab.input.key(key)
                && key.code == KeyCode::Enter
            {
                tab.input.newline();
            }
        }
    }

    Out::None
}

fn dispatch_tab_mouse(tab: &mut MergeTab, event: MouseEvent) -> Out {
    let at = Position {
        x: event.column,
        y: event.row,
    };

    let down = matches!(event.kind, MouseEventKind::Down(MouseButton::Left | MouseButton::Right));

    if tab.detail.is_none() || tab.side.rect.contains(at) {
        if down {
            tab.side.keys = true;
            tab.input_focus = false;
        }

        let pick = tab.list.mouse(event);

        return tab.take(pick);
    }

    let Some(detail) = tab.detail.as_mut() else {
        return Out::None;
    };

    if tab.input_rect.contains(at) {
        if down {
            tab.input_focus = true;
            tab.side.keys = false;
        }

        tab.input.mouse(event);
        return Out::None;
    }

    if down {
        tab.input_focus = false;
        tab.side.keys = false;
    }

    let act = detail.mouse(event);

    MergeTab::act(act)
}
