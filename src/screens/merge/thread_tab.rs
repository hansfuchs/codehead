//! The thread view's merge tab: the thread's PRs as a list left of the PR in view, as the start
//! screen's merge tab shows the owner's (`merge_tab.rs`), with the filters on the thread's scope
//! (`pr_list/scoped.rs`). Enter / a click on a row opens its PR, esc in the PR gives the keys
//! back to the list. A narrow pane: the PR alone, esc shows the list in its place.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};

use super::draw::load_cached_pull_request;
use super::merge_tab::{PICKER_HINTS, SIDE_MIN, SIDE_WIDTH, Side, side_rects};
use super::pr_list::{Pick, PrList};
use super::views::Sub;
use super::{Act, Merge};
use crate::infra::gh::{Item, Pr, PrRef};
use crate::ui::theme;

pub(crate) struct ThreadTab {
    /// The PR in view, the reads of every PR of the thread.
    pub(crate) detail: Merge,
    list: PrList,
    side: Side,
    /// 0 room for the sidebar: the list shows in the PR's place.
    listing: bool,
    /// A PR the thread view opened: its row shows with the next draw.
    reveal: bool,
}

impl ThreadTab {
    pub(crate) fn for_thread(id: &str) -> ThreadTab {
        ThreadTab::of(Merge::for_thread(id))
    }

    pub(crate) fn of(detail: Merge) -> ThreadTab {
        ThreadTab {
            detail,
            list: PrList::scoped(),
            side: Side::default(),
            listing: false,
            reveal: false,
        }
    }

    fn split(&self) -> bool {
        self.side.rect.width > 0
    }

    /// The list has the keys (else the PR).
    fn list_keys(&self) -> bool {
        if self.detail.prs.is_empty() {
            return false;
        }

        if self.split() { self.side.keys } else { self.listing }
    }

    /// Esc from the PR reaches the list: the sidebar, or the list in the PR's place.
    fn list_in_reach(&self) -> bool {
        self.split() || self.detail.prs.len() > 1
    }

    /// Esc is the tab's: an input, a dropdown, the date picker, the way back to the list.
    pub(crate) fn takes_esc(&self) -> bool {
        self.detail.takes_esc() || self.list.picking() || (!self.list_keys() && self.list_in_reach())
    }

    pub(crate) fn typing(&self) -> bool {
        self.list.picking() || self.detail.typing()
    }

    /// Show PR (the PR has the keys).
    pub(crate) fn show(&mut self, pr: &PrRef) {
        self.detail.show(pr);
        self.side.keys = false;
        self.listing = false;
        self.reveal = true;
    }

    /// `[ ]`: the PR DELTA rows on in the list.
    pub(crate) fn step(&mut self, delta: isize) {
        self.sync();

        if let Some(pr) = self.list.step(delta) {
            self.detail.show(&pr);
        }
    }

    fn take(&mut self, pick: Pick) -> Act {
        match pick {
            Pick::Open(entry) => {
                self.detail.show(&entry.item.pr);
                self.side.keys = false;
                self.listing = false;

                Act::None
            }
            Pick::Toast(toast) => Act::Toast(toast),
            Pick::None => Act::None,
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Act {
        // r: the PR and the thread's PRs (the list has 0 read of its own)
        let read = key.code == KeyCode::Char('r') && !self.list.picking();

        if self.list_keys() && !read {
            let pick = self.list.key(key);

            return self.take(pick);
        }

        if key.code == KeyCode::Esc && !self.detail.takes_esc() && self.list_in_reach() {
            self.side.keys = true;
            self.listing = true;
            self.list.focus_rows();

            return Act::None;
        }

        self.detail.key(key)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Act {
        let at = Position::new(event.column, event.row);
        let down = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

        let on_list = if self.split() {
            self.side.rect.contains(at)
        } else {
            self.list_keys()
        };

        if down && !self.detail.prs.is_empty() {
            self.side.keys = on_list;
        }

        if on_list {
            let pick = self.list.mouse(event);

            return self.take(pick);
        }

        self.detail.mouse(event)
    }

    pub(crate) fn hints(&self) -> String {
        if self.list.picking() {
            return PICKER_HINTS.into();
        }

        if self.list_keys() {
            return "←→ filter · ↑↓ filter lines, PRs · enter: open, pick a date · r: read again ".into();
        }

        if self.detail.prs.is_empty() || !self.list_in_reach() {
            return self.detail.hints();
        }

        format!("{}· esc: the list ", self.detail.hints())
    }

    /// The list's rows: the thread's PRs with data, the scope's lines for them.
    fn sync(&mut self) {
        let items = items(&mut self.detail);
        let viewer = viewer(&self.detail);

        self.list.set_scope(items, viewer);
        self.list.opened = self.detail.current().cloned();

        if let (true, Some(pr)) = (std::mem::take(&mut self.reveal), &self.list.opened) {
            let pr = pr.clone();

            self.list.reveal(&pr);
        }
    }

    /// The columns the tab fills of ROOM: the list as a sidebar (wide) + the PR's text at its
    /// cap. The host gives the columns right of them to the chat. None: the tab fills ROOM (0
    /// PRs, the PR's changes, the list in the PR's place).
    pub(crate) fn width_cap(&self, room: u16) -> Option<u16> {
        let diff = self.detail.tab_ref().is_some_and(|tab| tab.sub == Sub::Changes);

        if self.detail.prs.is_empty() || diff {
            return None;
        }

        // the text's cap, 1 empty column left and right of it
        let text = super::overview::MAX_WIDTH as u16 + 2;

        if room >= SIDE_MIN {
            return Some(SIDE_WIDTH + 1 + text);
        }

        (!self.listing || self.detail.prs.len() < 2).then_some(text)
    }

    /// FOCUSED: the tab has the keys (else the prompt).
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        self.sync();
        self.side.rect = Rect::default();

        // 0 PRs: the PR view says why
        if self.detail.prs.is_empty() {
            self.detail.draw(frame, area, focused);
            return;
        }

        let wide = area.width >= SIDE_MIN;

        self.list.narrow = wide;
        self.listing &= self.detail.prs.len() > 1;

        if !wide && self.listing {
            self.list.draw(frame, area, focused);
            return;
        }

        if !wide {
            self.detail.draw(frame, area, focused);
            return;
        }

        let (side, right) = side_rects(area);

        self.side.rect = side;
        let list_on = focused && self.side.keys;

        self.list.draw(frame, side, list_on);
        theme::fill(frame.buffer_mut(), side, theme::section());
        self.detail.draw(frame, right, focused && !list_on);
    }
}

/// The thread's PRs with data (a read, the disk cache) as rows of the list.
fn items(merge: &mut Merge) -> Vec<Item> {
    let prs = merge.prs.clone();

    for pr in &prs {
        load_cached_pull_request(merge, pr);
    }

    prs.iter()
        .filter_map(|pr| merge.tabs.get(pr)?.pr.as_ref())
        .map(item_of)
        .collect()
}

/// The login the PRs were read with.
fn viewer(merge: &Merge) -> Option<String> {
    merge
        .tabs
        .values()
        .filter_map(|tab| tab.pr.as_ref())
        .map(|pr| pr.viewer.clone())
        .find(|login| !login.is_empty())
}

fn item_of(pr: &Pr) -> Item {
    Item {
        pr: pr.pr.clone(),
        title: pr.title.clone(),
        url: pr.url.clone(),
        state: pr.state,
        created: pr.created,
        // a PR's read has 0 time of its last activity: when it opened, merged, closed
        updated: pr.merged.or(pr.closed).unwrap_or(pr.created),
        head: pr.head.clone(),
        author: pr.author.clone(),
        requested: pr.requested.clone(),
        review: pr.review.clone(),
        involved: true,
        ..Item::default()
    }
}

#[cfg(test)]
#[path = "merge_thread_tab_tests.rs"]
mod tests;
