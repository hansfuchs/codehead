//! The pull requests of the owner's accounts (GitHub, GitLab): their own, the ones that involve
//! them, the ones of the repos of their account and orgs. 1 flat list, the latest activity first,
//! under the filter lines (`filter_bar.rs`): the start screen's merge tab and the menu's. Each PR
//! with its thread, if one has it: a checkout of the thread on the PR's branch, or the PR among
//! the thread's PRs the merge tab found (`<data>/prs/threads.json`).
//!
//! Read in the background: the last list from `<data>/prs/all.json` at once, the providers again
//! when it is older than 2 min (r: now, 3 s apart).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Color;
use serde_json::{Value, json};

use crate::infra::gh::{self, Item, Provider, State};
use crate::ui::theme;

const STALE: Duration = Duration::from_secs(120);
const MIN_MANUAL: Duration = Duration::from_secs(3);

/// A thread of a PR.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Link {
    pub id: String,
    pub title: String,
    pub dir: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub item: Item,
    pub thread: Option<Link>,
}

/// What a key / click picked.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Pick {
    None,
    Open(Box<Entry>),
    Toast(String),
}

#[derive(Default)]
pub(crate) struct PrList {
    entries: Vec<Entry>,
    meta: Meta,
    read: ReadState,
    bar: FilterBar,
    /// Index into the PR rows.
    cursor: usize,
    offset: usize,
    /// The view follows the cursor (a key moved it); a mouse scroll frees the view.
    free: bool,
    rows: Vec<(Rect, usize)>,
    /// Data version: up with each read that brings new PRs (the list dissolves in).
    version: u64,
    fx: crate::ui::dissolve::Dissolve,
    /// The list as a sidebar left of the open PR (the host sets it): 1 click opens.
    pub(crate) narrow: bool,
    /// Rows per PR (last draw): 2 in the sidebar and under `ROW_MIN` columns, else 1.
    row_height: u16,
    /// The PR the host shows next to the list: its rows have a mark.
    pub(crate) opened: Option<gh::PrRef>,
    /// A thread's list: the author pick follows its PRs until the owner picks a filter.
    auto_author: bool,
    /// The row `space` over the filter lines.
    space_row: space_row::SpaceRow,
}

/// A read of the providers: the PRs and who reads them. Err: 0 provider answered.
type Read = Result<(Vec<Entry>, Meta), String>;

/// What a read sends: each search's PRs as it ends (a slow search holds back only its own), then
/// the whole read.
enum Message {
    Part(Vec<Item>),
    Done(Read),
}

#[derive(Default)]
struct ReadState {
    receiver: Option<Receiver<Message>>,
    at: Option<Instant>,
    cached: bool,
    /// The filter picks came from the disk: each new pick goes back there.
    stored: bool,
    error: Option<String>,
}

impl PrList {
    /// Tests: ENTRIES as read by the viewer `me`.
    #[cfg(test)]
    pub(crate) fn with(entries: Vec<Entry>) -> PrList {
        PrList {
            entries,
            meta: Meta {
                me: vec!["me".into()],
                ..Meta::default()
            },
            read: ReadState {
                at: Some(Instant::now()),
                cached: true,
                ..ReadState::default()
            },
            ..Default::default()
        }
    }

    /// The list shows: the cache at once, a read when it is stale.
    pub(crate) fn ensure(&mut self) {
        if !self.read.cached && !cfg!(test) {
            self.read.cached = true;
            (self.entries, self.meta) = cached();
            self.bar.picked = saved_filters();
            self.read.stored = true;
            self.space_row.spaces = crate::domain::spaces::all();
        }

        if self.read.receiver.is_none() && self.read.at.is_none_or(|at| at.elapsed() > gh::stretch(STALE)) {
            self.start();
        }
    }

    fn start(&mut self) {
        self.read.at = Some(Instant::now());

        if cfg!(test) {
            return;
        }

        let (tx, rx) = crate::infra::bus::channel();

        let focus = self.bar.picked.search();

        std::thread::spawn(move || read_into(&tx, focus));

        self.read.receiver = Some(rx);
    }

    /// A read is on its way.
    pub(crate) fn reading(&self) -> bool {
        self.read.receiver.is_some()
    }

    /// A finished read applies. True: a redraw is due.
    pub(crate) fn poll(&mut self) -> bool {
        poll_entries(self)
    }

    /// The PRs the filters keep, the latest activity first (indexes into the entries).
    fn shown(&self) -> Vec<usize> {
        let mut shown: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                self.bar.picked.keeps(&self.entries[i].item, &self.meta) && self.in_space(&self.entries[i].item)
            })
            .collect();

        shown.sort_by_key(|&i| std::cmp::Reverse(self.entries[i].item.updated));

        shown
    }

    /// The PR of the cursor's row, if the PR view can show it (GitHub).
    pub(crate) fn picked(&self) -> Option<gh::PrRef> {
        let shown = self.shown();
        let item = &self.entries[*shown.get(self.cursor.min(shown.len().saturating_sub(1)))?].item;

        (item.provider == Provider::GitHub).then(|| item.pr.clone())
    }

    /// The 1st filter line has the keys (↑ leaves the list).
    pub(crate) fn at_top(&self) -> bool {
        if self.has_spaces() {
            return self.space_row.focus;
        }

        self.bar.line == Some(0)
    }

    /// The date picker of the line `updated` is open: every key is its own (esc too).
    pub(crate) fn picking(&self) -> bool {
        self.bar.window.picking()
    }

    /// The PR rows get the keys (the host's tab row hands them over, as the threads list: the
    /// list first, ↑ from its 1st row reaches the filter lines).
    pub(crate) fn focus_rows(&mut self) {
        self.bar.line = None;
        self.space_row.focus = false;
    }

    /// The filters changed: the list from its top, the picks kept for the next start.
    fn refilter(&mut self) {
        self.cursor = 0;
        self.offset = 0;
        self.auto_author = false;

        if self.read.stored {
            save_filters(&self.bar.picked);
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent) -> Pick {
        handle_key(self, key)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> Pick {
        handle_mouse(self, event)
    }

    /// The list in AREA: the cache at once, a read's new PRs dissolve in. FOCUSED: the list has
    /// the keys (a filter line or the PR rows).
    pub(crate) fn draw(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        draw_now(self, frame, area, focused);
        let head = head_rows(self);
        let list = Rect {
            y: area.y + head,
            height: area.height.saturating_sub(head),
            ..area
        };

        self.fx.apply(frame, list, self.version);
        self.bar.window.draw_picker(frame, area);
    }
}

fn state_mark(state: State) -> (&'static str, Color) {
    match state {
        State::Open => ("●", theme::pal().success()),
        State::Draft => ("◌", theme::pal().subtext0),
        State::Merged => ("◆", theme::pal().merged()),
        State::Closed => ("✕", theme::pal().error()),
    }
}

#[cfg(test)]
#[path = "merge_pr_list_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "merge_pr_list_read_tests.rs"]
mod read_tests;

pub(crate) use crate::domain::pull_requests::{remember, remembered};

/// A read of the providers to TX: the PRs of FOCUS (the filters' search) and each search's as
/// it ends, then the whole read.
fn read_into(tx: &crate::infra::bus::Tx<Message>, focus: Option<(String, bool)>) {
    let part = |items| {
        let _ = tx.send(Message::Part(items));
    };

    let read = load(&part, focus);

    let _ = tx.send(Message::Done(read));
}

fn poll_entries(list: &mut PrList) -> bool {
    let Some(rx) = &list.read.receiver else {
        return false;
    };

    let messages: Vec<Message> = rx.try_iter().collect();
    let dirty = !messages.is_empty();

    for message in messages {
        match message {
            Message::Part(items) => apply_part(list, items),
            Message::Done(read) => apply_read(list, read),
        }
    }

    dirty
}

/// ITEMS of 1 search into the list shown: a known PR updated (its thread stays), a new one at
/// the end. The whole read replaces the list after.
fn apply_part(list: &mut PrList, items: Vec<Item>) {
    let mut at: HashMap<(Provider, gh::PrRef), usize> = list
        .entries
        .iter()
        .enumerate()
        .map(|(i, entry)| ((entry.item.provider, entry.item.pr.clone()), i))
        .collect();
    let before = list.entries.clone();

    for mut item in items {
        let key = (item.provider, item.pr.clone());

        let Some(&i) = at.get(&key) else {
            at.insert(key, list.entries.len());
            list.entries.push(Entry { item, thread: None });
            continue;
        };

        item.involved |= list.entries[i].item.involved;
        list.entries[i].item = item;
    }

    if list.entries != before {
        list.version += 1;
    }
}

fn apply_read(list: &mut PrList, result: Read) {
    list.read.receiver = None;

    match result {
        Ok((entries, meta)) => {
            if entries != list.entries {
                list.version += 1;
            }

            list.entries = entries;
            list.meta = meta;
            list.read.error = None;
        }
        Err(error) => list.read.error = Some(error),
    }
}

fn handle_key(list: &mut PrList, key: KeyEvent) -> Pick {
    list.free = false;

    if list.picking() {
        if list.bar.window.key(key, &mut list.bar.picked) {
            list.refilter();
        }

        return Pick::None;
    }

    if list.space_row.focus {
        list.space_key(key);
        return Pick::None;
    }

    match key.code {
        KeyCode::Left | KeyCode::Right => {
            let delta = if key.code == KeyCode::Right { 1 } else { -1 };

            if list.bar.step(delta, &list.entries, &list.meta) {
                list.refilter();
            }
        }
        KeyCode::Char('r') => return read_again(list),
        _ if list.bar.line.is_some() => filter_line_key(list, key),
        _ => return rows_key(list, key),
    }

    Pick::None
}

fn read_again(list: &mut PrList) -> Pick {
    if list.read.receiver.is_some() || list.read.at.is_some_and(|at| at.elapsed() < MIN_MANUAL) {
        return Pick::Toast("pull requests: a read on its way".into());
    }

    list.start();

    Pick::Toast("pull requests: reading".into())
}

fn filter_line_key(list: &mut PrList, key: KeyEvent) {
    match key.code {
        KeyCode::Up | KeyCode::Char('k') if list.bar.line == Some(0) => {
            list.up_from_filters();
        }
        KeyCode::Up | KeyCode::Char('k') => list.bar.up(),
        KeyCode::Down | KeyCode::Char('j') => list.bar.down(&list.meta),
        KeyCode::Enter if list.bar.on_window(&list.meta) => list.bar.window.open(&list.bar.picked),
        KeyCode::Enter => list.bar.line = None,
        KeyCode::Backspace | KeyCode::Delete if list.bar.on_window(&list.meta) => clear_day(list),
        _ => {}
    }
}

/// Backspace on a date field: 0 day there.
fn clear_day(list: &mut PrList) {
    if list.bar.window.clear(&mut list.bar.picked) {
        list.refilter();
    }
}

fn rows_key(list: &mut PrList, key: KeyEvent) -> Pick {
    use crate::ui::sidebar_nav::Move;

    let shown = list.shown();
    let step = crate::ui::sidebar_nav::key(&key, list.cursor, shown.len(), crate::ui::sidebar_nav::Letters::On);

    match step {
        Some(Move::Past(true)) => return enter_bar(list),
        Some(Move::Row(i)) => list.cursor = i,
        Some(Move::Open) => return open_at(list, &shown),
        None if key.code == KeyCode::Enter => return open_at(list, &shown),
        _ => {}
    }

    Pick::None
}

fn enter_bar(list: &mut PrList) -> Pick {
    list.bar.enter_from_below(&list.meta);
    Pick::None
}

fn open_at(list: &PrList, shown: &[usize]) -> Pick {
    shown
        .get(list.cursor)
        .map_or(Pick::None, |&i| open(list.entries[i].clone()))
}

/// The PR view reads GitHub: a GitLab merge request opens in the browser.
fn open(entry: Entry) -> Pick {
    if entry.item.provider == Provider::GitHub {
        return Pick::Open(Box::new(entry));
    }

    if crate::infra::browser::open_url(&entry.item.url) {
        Pick::Toast("GitLab: the merge request opens in the browser".into())
    } else {
        Pick::Toast("GitLab: 0 URL to open".into())
    }
}

fn handle_mouse(list: &mut PrList, event: MouseEvent) -> Pick {
    let at = Position {
        x: event.column,
        y: event.row,
    };

    if list.picking() {
        if list.bar.window.mouse(event, &mut list.bar.picked) {
            list.refilter();
        }

        return Pick::None;
    }

    match event.kind {
        MouseEventKind::ScrollDown => {
            list.free = true;
            list.offset += 3;
        }
        MouseEventKind::ScrollUp => {
            list.free = true;
            list.offset = list.offset.saturating_sub(3);
        }
        MouseEventKind::Down(MouseButton::Left) => return click_list(list, at),
        _ => {}
    }

    Pick::None
}

fn click_list(list: &mut PrList, at: Position) -> Pick {
    if list.space_click(at) {
        return Pick::None;
    }

    list.space_row.focus = false;
    let before = list.bar.picked.clone();

    if list.bar.click(at, &list.entries, &list.meta) {
        // a click on a date field opens its picker: 0 new pick, the list stays where it is
        if list.bar.picked != before {
            list.refilter();
        }

        return Pick::None;
    }

    if let Some(&(_, row_index)) = list.rows.iter().find(|(area, _)| area.contains(at)) {
        let again = list.bar.line.is_none() && list.cursor == row_index;

        list.free = true;
        list.bar.line = None;
        list.cursor = row_index;

        if list.narrow || again {
            return list.key(KeyEvent::from(KeyCode::Enter));
        }
    }

    Pick::None
}

mod drawing;
use drawing::{draw_now, head_rows};

mod filter_bar;
use filter_bar::FilterBar;

mod filters;
pub(crate) use filters::Meta;

mod scoped;

mod space_row;
#[cfg(test)]
pub(crate) use space_row::tests::pr_list_on_space_row;

mod store;
use store::{cached, load, save_filters, saved_filters};

mod window;
