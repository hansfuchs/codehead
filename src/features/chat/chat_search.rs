//! ctrl+f in the chat: a search bar right below the chat. Each query word must match a message (the
//! rule of `search.rs`): a substring, else fuzzy inside 1 word. Searched: the
//! owner's and the agents' messages, notes, flow lines, shell commands + output, answered asks, the tool calls
//! of a run (their 1-line summary), subagent reports. The matches go in stream order; the bar
//! starts on the newest one. enter / ↑: the next older match, shift+enter: the next newer one
//! (both wrap). Below the query: the agents as tabs (the sidebar's status row). ↓: to that row, ←→: pick 1 (only its
//! items match; 0 query word: its messages, 0 tool runs; the rest of the stream hides), ↑: back to
//! the query. esc: the bar closes, the stream stays where it is.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use crate::domain::search::{self, Msg};
use crate::features::chat::{self, Item};
use crate::ui::tab_group::TabGroup;
use crate::ui::textarea::{Outcome, TextArea};
use crate::ui::theme;

/// The last items whose texts a refresh builds again (they grow in place).
const TAIL: usize = 4;

/// What a key asks the view to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    /// Not a key of the bar: the view's.
    Pass,
    /// Used, 0 move.
    None,
    /// Show item I (index in `Thread::items`).
    Show(usize),
    /// The bar closed.
    Close,
}

pub(crate) struct ChatSearch {
    pub open: bool,
    /// The bar takes the keys (else the prompt does; ctrl+f gives them back).
    pub focus: bool,
    pub input: TextArea,
    /// Items that match, in stream order.
    hits: Vec<usize>,
    /// Index in HITS of the shown match.
    cur: Option<usize>,
    /// The text of each item (the match input), built once per item.
    msgs: Vec<Msg>,
    /// The query, the picked agent and the item count of the last match run.
    seen: (String, Option<String>, usize),
    /// After a reset: the item of the shown match (the next refresh shows it again).
    keep: Option<usize>,
    /// The agents of the stream, in the order they first spoke: the agent row.
    names: Vec<String>,
    /// The picked agent of the row (None: all).
    agent: Option<String>,
    /// The agent row takes the keys (↓ from the query, ↑ back).
    on_agents: bool,
    tabs: TabGroup,
    /// The bar in the last draw.
    area: Rect,
}

impl Default for ChatSearch {
    fn default() -> Self {
        ChatSearch {
            open: false,
            focus: false,
            input: TextArea::new(true, "search the chat"),
            hits: Vec::new(),
            cur: None,
            msgs: Vec::new(),
            seen: (String::new(), None, 0),
            keep: None,
            names: Vec::new(),
            agent: None,
            on_agents: false,
            tabs: TabGroup::default(),
            area: Rect::default(),
        }
    }
}

impl ChatSearch {
    pub(crate) fn open(&mut self) {
        self.open = true;
        self.focus = true;
        self.input.move_end();
    }

    pub(crate) fn close(&mut self) {
        *self = ChatSearch::default();
    }

    /// The stream was built again with SHIFT items in front (the log's head): the texts and
    /// matches again, the shown match stays (its index + SHIFT).
    pub(crate) fn reset(&mut self, shift: usize) {
        self.keep = self.current().map(|i| i + shift);
        self.msgs.clear();
        self.seen.2 = usize::MAX;
        self.cur = None;
    }

    /// The query words (lowercased), 0 while closed.
    pub(crate) fn words(&self) -> Vec<String> {
        if self.open {
            search::words(&self.input.text())
        } else {
            Vec::new()
        }
    }

    /// An agent picked: the stream hides what does not match.
    pub(crate) fn filtering(&self) -> bool {
        self.open && self.agent.is_some()
    }

    /// The shown match (item index).
    pub(crate) fn current(&self) -> Option<usize> {
        self.cur.and_then(|cur| self.hits.get(cur).copied())
    }

    pub(crate) fn is_hit(&self, item: usize) -> bool {
        self.hits.binary_search(&item).is_ok()
    }

    /// The matches again when the query or the items changed. A new query: the newest match.
    /// New items only: the shown match stays. Some(item): the match to show. The last items can
    /// grow in place (a run's calls, a flow section's lines): their texts again each time.
    pub(crate) fn refresh(&mut self, thread: &chat::Thread) -> Option<usize> {
        refresh_chat_search(self, thread)
    }

    /// The next older (OLDER) or newer match, wrapping.
    fn step(&mut self, older: bool) -> Option<usize> {
        let count = self.hits.len();
        if count == 0 {
            return None;
        }

        let cur = self.cur.unwrap_or(count - 1);

        self.cur = Some(if older {
            (cur + count - 1) % count
        } else {
            (cur + 1) % count
        });
        self.current()
    }

    /// `3/12`, `0 matches`, or empty (0 query, 0 agent).
    pub(crate) fn label(&self) -> String {
        if self.input.text().trim().is_empty() && self.agent.is_none() {
            return String::new();
        }

        match self.cur {
            Some(cur) if !self.hits.is_empty() => format!("{}/{}", cur + 1, self.hits.len()),
            _ => "0 matches".into(),
        }
    }

    pub(crate) fn key(&mut self, key: KeyEvent, thread: &chat::Thread) -> Act {
        key_chat_search(self, key, thread)
    }

    /// A click on the bar takes the keys: on the query its cursor, on an agent the pick of it.
    pub(crate) fn mouse(&mut self, event: MouseEvent, thread: &chat::Thread) -> Act {
        let at = Position::new(event.column, event.row);
        if !self.open || !self.area.contains(at) {
            return Act::Pass;
        }

        let click = matches!(event.kind, MouseEventKind::Down(MouseButton::Left));

        if click {
            self.focus = true;
            self.on_agents = self.tabs.click(at);
        }

        if !self.input.mouse(event) && !click {
            return Act::Pass;
        }

        if !self.on_agents {
            return Act::None;
        }

        self.agent = self.tabs.i.checked_sub(1).and_then(|i| self.names.get(i).cloned());

        self.refresh(thread).map_or(Act::None, Act::Show)
    }

    /// The bar in AREA (2 rows; 0 rows: not drawn): ` find ` pill, the query, the count, the keys; below: the agent
    /// row in COLORS.
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect) {
        self.area = area;

        if area.height == 0 {
            return;
        }

        render_query_row(self, frame, Rect { height: 1, ..area });
        render_agent_row(
            self,
            frame,
            Rect {
                y: area.y + 1,
                height: 1,
                ..area
            },
        );
    }
}

/// The searched text of ITEM of THREAD.
fn item_text(thread: &chat::Thread, item: &Item) -> String {
    match item {
        Item::Prompt { text, .. } | Item::Text { text, .. } | Item::Note { text, .. } | Item::Edits { text, .. } => {
            text.clone()
        }
        Item::Run { calls, .. } => calls
            .iter()
            .map(|call| chat::call_summary(&call.name, &call.input))
            .collect::<Vec<_>>()
            .join("\n"),
        Item::Shell { command, output, .. } => format!("{command}\n{output}"),
        Item::Guard { refs, later, .. } => super::guard::guard_text(refs, later),
        Item::Settled { question, answer, .. } => format!("{question}\n{answer}"),
        Item::Kid { title, text, .. } => format!("{title}\n{text}"),
        Item::Sub { sub, .. } => thread
            .subs
            .get(*sub)
            .map_or_default(|sub| format!("{}\n{}", sub.description, sub.result)),
    }
}

/// The agent whose item ITEM is ("": the owner's).
fn agent_of(item: &Item) -> &str {
    match item {
        Item::Prompt { from, .. } if from != "owner" => from,
        Item::Text { agent, .. }
        | Item::Run { agent, .. }
        | Item::Note { agent, .. }
        | Item::Guard { agent, .. }
        | Item::Edits { agent, .. }
        | Item::Settled { agent, .. }
        | Item::Sub { agent, .. }
        | Item::Kid { agent, .. } => agent,
        Item::Prompt { .. } | Item::Shell { .. } => "",
    }
}

/// ITEM is what its agent said (0 tool run, 0 marker): the matches of a picked agent, 0 query.
fn is_message(item: &Item) -> bool {
    match item {
        Item::Text { text, .. } => !text.trim().is_empty(),
        Item::Prompt { .. } | Item::Note { .. } | Item::Settled { .. } | Item::Sub { .. } | Item::Kid { .. } => true,
        Item::Run { .. } | Item::Guard { .. } | Item::Edits { .. } | Item::Shell { .. } => false,
    }
}

fn msg_of(thread: &chat::Thread, item: &Item) -> Msg {
    Msg::new("", "", agent_of(item), 0, &item_text(thread, item))
}

/// The agents of MSGS, each once, in the order they first spoke.
fn known_agents(msgs: &[Msg]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();

    for message in msgs {
        // `setup`: the worktree's setup script, 0 agent to filter by
        if !message.from.is_empty() && message.from != "setup" && !names.contains(&message.from) {
            names.push(message.from.clone());
        }
    }

    names
}

/// MESSAGE (of ITEM) matches the agent AGENT (None: any) and the words WORDS.
fn matches(message: &Msg, item: &Item, agent: Option<&str>, words: &[String]) -> bool {
    let Some(agent) = agent else {
        return search::hit(message, words);
    };

    message.from == agent
        && if words.is_empty() {
            is_message(item)
        } else {
            search::hit(message, words)
        }
}

/// LINE with the substring hits of WORDS (lowercased) marked (accent background).
pub(crate) fn mark(line: &Line<'static>, words: &[String]) -> Line<'static> {
    let text: String = line.spans.iter().map(|span| span.content.as_ref()).collect();
    let low: Vec<char> = text
        .chars()
        .map(|character| character.to_lowercase().next().unwrap_or(character))
        .collect();
    let mut on = vec![false; low.len()];

    for word in words {
        mark_word(&low, &mut on, word);
    }

    if !on.contains(&true) {
        return line.clone();
    }

    let highlighted = theme::pill().add_modifier(Modifier::BOLD);
    let out: Vec<Span<'static>> = Vec::new();
    let at = 0;

    finish_mark(line, &on, highlighted, out, at)
}

fn mark_word(low: &[char], on: &mut [bool], word: &str) {
    let word: Vec<char> = word.chars().collect();
    if word.is_empty() || word.len() > low.len() {
        return;
    }

    for i in 0..=low.len() - word.len() {
        if low[i..i + word.len()] == word[..] {
            on[i..i + word.len()].iter_mut().for_each(|marked| *marked = true);
        }
    }
}

fn finish_mark(
    line: &Line<'static>,
    on: &[bool],
    highlighted: ratatui::prelude::Style,
    mut out: Vec<Span<'static>>,
    mut at: usize,
) -> Line<'static> {
    for span in &line.spans {
        mark_span(on, highlighted, &mut out, &mut at, span);
    }

    Line {
        spans: out,
        ..line.clone()
    }
}

fn mark_span(
    on: &[bool],
    highlighted: ratatui::prelude::Style,
    out: &mut Vec<Span<'static>>,
    at: &mut usize,
    span: &Span<'_>,
) {
    let chars: Vec<char> = span.content.chars().collect();
    let mut buf = String::new();
    let mut cur: Option<bool> = None;

    for (j, character) in chars.iter().enumerate() {
        push_char(
            SearchRunState {
                on,
                highlighted,
                out,
                at,
                buf: &mut buf,
                cur: &mut cur,
            },
            span,
            j,
            *character,
        );
    }

    if !buf.is_empty() {
        out.push(Span::styled(
            buf,
            if cur == Some(true) {
                span.style.patch(highlighted)
            } else {
                span.style
            },
        ));
    }

    *at += chars.len();
}

fn push_char(context: SearchRunState<'_>, span: &Span<'_>, j: usize, character: char) {
    let SearchRunState {
        on,
        highlighted,
        out,
        at,
        buf,
        cur,
    } = context;

    let marked = on.get(*at + j).copied().unwrap_or(false);

    if cur.is_some_and(|was| was != marked) {
        out.push(Span::styled(
            std::mem::take(buf),
            if *cur == Some(true) {
                span.style.patch(highlighted)
            } else {
                span.style
            },
        ));
    }

    *cur = Some(marked);
    buf.push(character);
}

#[cfg(test)]
#[path = "chat_chat_search_tests.rs"]
mod tests;

fn refresh_chat_search(bar: &mut ChatSearch, thread: &chat::Thread) -> Option<usize> {
    if !bar.open {
        return None;
    }

    let query = bar.input.text();
    let count = thread.items.len();
    let mut grown = false;
    let mut grow: Vec<usize> = (count.saturating_sub(TAIL)..count).chain(thread.open_runs()).collect();

    grow.sort_unstable();
    grow.dedup();
    let have = count.min(bar.msgs.len());

    for i in grow.into_iter().filter(|&i| i < have) {
        let text = item_text(thread, &thread.items[i]);

        if bar.msgs[i].text != text {
            bar.msgs[i] = Msg::new("", "", agent_of(&thread.items[i]), 0, &text);
            grown = true;
        }
    }

    if query == bar.seen.0 && bar.agent == bar.seen.1 && count == bar.seen.2 && !grown {
        return None;
    }

    let new_query = query != bar.seen.0 || bar.agent != bar.seen.1;

    // a rebuilt stream (the log's head came in): the texts again
    if bar.msgs.len() > count || bar.seen.2 > count {
        bar.msgs.clear();
    }

    while bar.msgs.len() < count {
        let i = bar.msgs.len();

        bar.msgs.push(msg_of(thread, &thread.items[i]));
    }

    let shown = bar.keep.take().or_else(|| bar.current());
    let words = search::words(&query);

    bar.names = known_agents(&bar.msgs);
    bar.hits = (0..count)
        .filter(|&i| matches(&bar.msgs[i], &thread.items[i], bar.agent.as_deref(), &words))
        .collect();
    bar.seen = (query, bar.agent.clone(), count);

    bar.cur = match shown {
        Some(item) if !new_query => bar.hits.iter().position(|&hit| hit == item),
        _ => bar.hits.len().checked_sub(1),
    };

    if new_query { bar.current() } else { None }
}

fn key_chat_search(bar: &mut ChatSearch, key: KeyEvent, thread: &chat::Thread) -> Act {
    if !bar.open || !bar.focus {
        return Act::Pass;
    }

    let plain = key.modifiers.is_empty();

    match key.code {
        KeyCode::Esc => {
            bar.close();
            return Act::Close;
        }
        KeyCode::Enter if key.modifiers == KeyModifiers::SHIFT => {
            return bar.step(false).map_or(Act::None, Act::Show);
        }
        KeyCode::Up if plain && bar.on_agents => {
            bar.on_agents = false;
            return Act::None;
        }
        KeyCode::Enter | KeyCode::Up if plain => return bar.step(true).map_or(Act::None, Act::Show),
        KeyCode::Down if plain => {
            bar.on_agents = true;
            return Act::None;
        }
        KeyCode::Left | KeyCode::Right if plain && bar.on_agents => {
            return pick_agent(bar, thread, key.code == KeyCode::Right);
        }
        _ => {}
    }

    // typing: back to the query
    bar.on_agents = false;

    if matches!(bar.input.key(key), Outcome::Ignored) {
        return Act::Pass;
    }

    bar.refresh(thread).map_or(Act::None, Act::Show)
}

/// The agent left (or right: NEXT) of the picked one in the agent row, `all` first; wraps.
fn pick_agent(bar: &mut ChatSearch, thread: &chat::Thread, next: bool) -> Act {
    // the names come with a refresh: a key before the 1st draw still sees them
    bar.refresh(thread);
    let count = bar.names.len() + 1;
    let at = bar
        .agent
        .as_ref()
        .and_then(|agent| bar.names.iter().position(|name| name == agent))
        .map_or(0, |i| i + 1);

    let at = if next {
        (at + 1) % count
    } else {
        (at + count - 1) % count
    };

    bar.agent = at.checked_sub(1).and_then(|i| bar.names.get(i).cloned());

    bar.refresh(thread).map_or(Act::None, Act::Show)
}

/// The query as the filter row of a list (the threads sidebar's look), the match count right.
fn render_query_row(bar: &mut ChatSearch, frame: &mut Frame, area: Rect) {
    let label = bar.label();
    let focused = bar.focus && !bar.on_agents;

    crate::ui::filter_row::draw_input(
        frame,
        area,
        &mut bar.input,
        focused,
        "ctrl+f: search the chat",
        &format!("{label} "),
    );
}

/// `agent`, then `all` and each agent as tabs (the sidebar's status row); the keys after them.
fn render_agent_row(bar: &mut ChatSearch, frame: &mut Frame, area: Rect) {
    let labels: Vec<String> = std::iter::once("all".to_string())
        .chain(bar.names.iter().cloned())
        .collect();
    let focused = bar.focus && bar.on_agents;

    bar.tabs.i = bar
        .agent
        .as_ref()
        .and_then(|agent| bar.names.iter().position(|name| name == agent))
        .map_or(0, |i| i + 1);
    bar.tabs.draw(frame, area, "agent", &labels, focused);

    let keys = match (bar.focus, bar.on_agents) {
        (false, _) => "",
        (true, false) => "↑: older · shift+enter: newer · ↓: agents",
        (true, true) => "←→: agent · ↑: query",
    };

    let Some(x) = bar.tabs.end() else {
        return;
    };

    frame.render_widget(
        Paragraph::new(Span::styled(keys, theme::muted())),
        Rect {
            x: x + 1,
            width: area.right().saturating_sub(x + 1),
            height: 1,
            ..area
        },
    );
}

pub(super) struct SearchRunState<'render> {
    pub(super) on: &'render [bool],
    pub(super) highlighted: ratatui::prelude::Style,
    pub(super) out: &'render mut Vec<Span<'static>>,
    pub(super) at: &'render mut usize,
    pub(super) buf: &'render mut String,
    pub(super) cur: &'render mut Option<bool>,
}
