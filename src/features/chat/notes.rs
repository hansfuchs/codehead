//! The lines between messages: a band when it is the owner's turn, a hairline for what happened.

use super::note_words::{back_at, edited_by, in_sub, listed, names_in, offline, unproven_sentence, waited};
use super::{
    Drawn, Fold, Hit, Item, Line, Modifier, Row, Span, Style, Thread, UnicodeWidthStr, clock, markdown, theme,
};
use std::collections::{HashMap, HashSet};

const RULE_CELLS: usize = 8;
const SUMMARIZED: &str = "summarized its memory here";
const UNVERIFIED: &str = " · not verified: ";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Level {
    /// The owner's turn: the chat's only coloured band.
    Turn,
    /// It happened.
    Line,
    /// The owner answered: nothing is left to say.
    Gone,
}

#[derive(Clone, Debug)]
pub(crate) struct Note {
    pub agent: String,
    pub level: Level,
    /// `waits for you`, `joined`: follows the agent's name.
    pub head: String,
    /// What the band asks for.
    pub text: String,
    /// The band's next rows, or what an opened hairline shows.
    pub under: String,
    /// The fold of a hairline with `under`.
    pub key: usize,
    /// What `enter` sends to the agent from an empty prompt.
    pub retry: bool,
}

impl Note {
    pub(crate) fn line(agent: impl Into<String>, head: impl Into<String>) -> Self {
        Self {
            agent: agent.into(),
            level: Level::Line,
            head: head.into(),
            text: String::new(),
            under: String::new(),
            key: 0,
            retry: false,
        }
    }

    pub(super) fn band(agent: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            level: Level::Turn,
            text: text.into(),
            ..Self::line(agent, "waits for you")
        }
    }

    fn settle(&mut self) {
        self.level = if self.retry { Level::Line } else { Level::Gone };
        self.text.clear();
        self.under.clear();
    }

    /// KEY: its fold, when it had 0 text to open until now.
    fn add_under(&mut self, more: &str, key: usize) {
        if !self.under.contains(more) {
            self.under = format!("{}\n{more}", self.under).trim().to_string();
        }

        if self.key == 0 && !self.under.is_empty() {
            self.key = key;
        }
    }

    /// `ada, bob and eve`.
    fn add_agent(&mut self, agent: &str) {
        let names: Vec<&str> = names_in(&self.agent).chain([agent]).collect();

        self.agent = listed(&names);
    }

    /// The searched text.
    pub(crate) fn full_text(&self) -> String {
        [self.head.as_str(), &self.text, &self.under]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// An agent stopped on its usage limit, or on its way back.
pub(crate) struct Wait {
    item: usize,
    since: u64,
    at: u64,
}

#[derive(Default)]
pub(crate) struct Notes {
    /// Per agent: the status it set in its turn, shown under its last message.
    due: HashMap<String, Note>,
    /// Per (agent, title of its sub-thread): its limit line.
    waits: HashMap<(String, String), Wait>,
    summarizing: HashSet<String>,
}

impl Thread {
    pub(super) fn note(&mut self, mut note: Note) -> usize {
        if note.level == Level::Line && !note.under.is_empty() {
            self.runs += 1;
            note.key = self.runs;
        }

        self.items.push(Item::Note(note));
        self.items.len() - 1
    }

    fn note_mut(&mut self, item: usize) -> Option<&mut Note> {
        match self.item_mut(item) {
            Some(Item::Note(note)) => Some(note),
            _ => None,
        }
    }

    /// STATE and TEXT of AGENT: under its last message, so a running turn keeps it until its end.
    pub(super) fn note_status(&mut self, agent: String, state: &str, text: &str) {
        let (text, unproven) = text.split_once(UNVERIFIED).unwrap_or_else(|| {
            text.strip_prefix(UNVERIFIED.trim_start_matches(" · "))
                .map_or((text, ""), |unproven| ("", unproven))
        });

        let note = if state == "done" {
            Note::line(agent.clone(), done_head(text, unproven))
        } else {
            Note {
                under: unproven_sentence(unproven),
                ..Note::band(agent.clone(), text)
            }
        };

        if self.busy.contains(&agent) {
            self.notes.due.insert(agent, note);
        } else {
            self.settle_bands(&agent);
            self.note(note);
        }
    }

    pub(super) fn note_due(&mut self, agent: &str) {
        if let Some(note) = self.notes.due.remove(agent) {
            self.note(note);
        }
    }

    /// AGENT goes on: its bands are answered. An error stays as a hairline: it tells why the agent starts over.
    pub(super) fn settle_bands(&mut self, agent: &str) {
        for i in 0..self.items.len() {
            self.settle_band(i, agent);
        }
    }

    fn settle_band(&mut self, i: usize, agent: &str) {
        let open = matches!(&self.items[i], Item::Note(note) if note.level == Level::Turn && note.agent == agent);

        if let Some(note) = self.note_mut(i).filter(|_| open) {
            note.settle();
        }
    }

    /// AGENT's turn ended on its usage limit MESSAGE: 1 line tells it, also when the agent said it.
    pub(super) fn limit_reached(&mut self, agent: &str, message: &str, ts: u64) {
        let said = matches!(self.items.last(), Some(Item::Text { agent: author, text, thoughts, .. })
            if author == agent && thoughts.is_empty() && text.trim() == message.trim());

        if said {
            let last = self.items.len() - 1;

            self.touched.set(self.touched.get().min(last));
            self.items.pop();
        }

        if self.waits_for_limit(agent) {
            return;
        }

        let item = self.note(Note {
            under: message.to_string(),
            ..Note::line(agent, "waits for its limit")
        });

        self.wait(agent, "", Wait { item, since: ts, at: 0 });
    }

    fn wait(&mut self, agent: &str, sub: &str, wait: Wait) {
        self.notes.waits.insert((agent.to_string(), sub.to_string()), wait);
    }

    /// AGENT is stopped on a usage limit now.
    pub(crate) fn waits_for_limit(&self, agent: &str) -> bool {
        self.notes.waits.contains_key(&(agent.to_string(), String::new()))
    }

    /// The host's word on AGENT's limit (`Kind::Resume`), SUB: in that sub-thread.
    pub(super) fn limit_changed(&mut self, agent: &str, (at, state, sub): (u64, &str, &str), ts: u64) {
        let id = (agent.to_string(), sub.to_string());

        if at > 0 {
            let known = self.notes.waits.remove(&id);
            let wait = known.unwrap_or_else(|| self.first_wait(agent, at, ts));

            let head = format!("{}waits for its limit, {}", in_sub(sub), back_at(at, wait.since));

            self.note_head(wait.item, head);
            self.wait(agent, sub, Wait { at, ..wait });
            return;
        }

        match state {
            "back" => self.limit_over(agent, sub, ts),
            "off" => self.limit_ends(&id, format!("{}stays stopped at its limit", in_sub(sub))),
            "failed" => self.limit_failed(&id),
            _ => {}
        }
    }

    fn first_wait(&mut self, agent: &str, at: u64, since: u64) -> Wait {
        let item = self.note(Note::line(agent, ""));

        Wait { item, since, at }
    }

    fn note_head(&mut self, item: usize, head: String) {
        if let Some(note) = self.note_mut(item) {
            note.head = head;
        }
    }

    fn limit_ends(&mut self, id: &(String, String), head: String) {
        if let Some(wait) = self.notes.waits.remove(id) {
            self.note_head(wait.item, head);
        }
    }

    /// AGENT wrote or ran something: it is back.
    pub(super) fn limit_over(&mut self, agent: &str, sub: &str, ts: u64) {
        let id = (agent.to_string(), sub.to_string());
        let Some(since) = self.notes.waits.get(&id).map(|wait| wait.since) else {
            return;
        };

        let waited = waited(ts.saturating_sub(since));

        self.limit_ends(
            &id,
            format!("{}waited {waited} for its limit, back since {}", in_sub(sub), clock(ts)),
        );
    }

    fn limit_failed(&mut self, id: &(String, String)) {
        let Some(wait) = self.notes.waits.remove(id) else {
            return;
        };
        let Some(note) = self.note_mut(wait.item) else { return };

        *note = Note {
            under: format!("tried three times since {}. enter: try again", clock(wait.at)),
            retry: true,
            ..Note::band(&id.0, format!("{}it did not come back after its limit", in_sub(&id.1)))
        };
    }

    /// The agent `enter` in an empty prompt wakes: the last band says so.
    pub(crate) fn retry_agent(&self) -> Option<&str> {
        self.items.iter().rev().find_map(|item| match item {
            Item::Note(note) if note.level == Level::Turn && note.retry => Some(note.agent.as_str()),
            _ => None,
        })
    }

    /// The owner's last message, if AGENT did nothing since it.
    pub(crate) fn unanswered(&self, agent: &str) -> Option<&str> {
        let last = self
            .items
            .iter()
            .rposition(|item| matches!(item, Item::Prompt { from, .. } if from == "owner"))?;
        let Item::Prompt { to, text, .. } = &self.items[last] else {
            return None;
        };

        let worked = self.items[last..]
            .iter()
            .any(|item| matches!(item, Item::Text { agent: by, .. } | Item::Run(super::Run { agent: by, .. }) if by == agent));

        (*to == [agent] && !worked).then_some(text)
    }

    /// AGENT's turn broke with MESSAGE: what broke, what to press.
    pub(super) fn note_error(&mut self, agent: &str, message: &str) {
        if self.note_hint(agent, message) {
            return;
        }

        let first = message.lines().next().unwrap_or_default();

        let (head, text, under) = if offline(message) || message.contains("Broken pipe") {
            (
                "lost its connection.",
                "enter: send again".to_string(),
                message.to_string(),
            )
        } else if message.contains("plan mode") || message.contains("ExitPlanMode") {
            (
                "is stuck in plan mode.",
                format!("settings › agents → {agent} → mode → autopilot, then enter: send again"),
                String::new(),
            )
        } else {
            let rest = message[first.len()..].trim();
            let under = [rest, "enter: send again"]
                .iter()
                .filter(|part| !part.is_empty())
                .copied()
                .collect::<Vec<_>>();

            ("stopped:", first.to_string(), under.join("\n"))
        };

        self.settle_bands(agent);
        self.note(Note {
            head: head.into(),
            under,
            retry: true,
            ..Note::band(agent, text)
        });
    }

    /// AGENT got the edits of others with its message: SUMMARY of who changed what.
    pub(super) fn note_edits(&mut self, agent: String, summary: &str) {
        let (who, names, more) = edited_by(summary);

        let whose: Vec<String> = who
            .iter()
            .map(|who| who.strip_prefix('@').map_or("your".into(), |name| format!("{name}’s")))
            .collect();
        let whose = listed(&whose.iter().map(String::as_str).collect::<Vec<_>>());

        let files = match (names.first(), names.len().saturating_sub(1) + more) {
            (None, _) => String::new(),
            (Some(name), 0) => format!(": {name}"),
            (Some(name), rest) => format!(": {name} and {rest} more"),
        };

        self.note(Note {
            under: summary.to_string(),
            ..Note::line(agent, format!("read {whose} edits{files}"))
        });
    }

    /// The comments check after AGENT's turn (`Kind::Comments`): 1 line.
    pub(super) fn note_comments(&mut self, agent: String, summary: &str) {
        self.note(Note::line(agent, summary));
    }

    /// AGENT's memory was summarized (`Kind::Compact`): 1 line until it speaks again.
    pub(super) fn note_memory(&mut self, agent: String, how: &str, (before, after): (u64, u64), why: &str) {
        self.notes.summarizing.remove(&agent);

        if how == "started" {
            self.notes.summarizing.insert(agent);
            return;
        }

        if self.waits_for_limit(&agent) {
            return;
        }

        let (head, under) = match how {
            "native" if before > 0 => (SUMMARIZED, format!("{}k → {}k tokens", before / 1000, after / 1000)),
            "native" => (SUMMARIZED, String::new()),
            "restart" => (
                SUMMARIZED,
                "it starts a new session, its summary goes with the next message".into(),
            ),
            _ => ("could not summarize its memory", why.to_string()),
        };

        let silent = self
            .items
            .iter()
            .rposition(|item| matches!(item, Item::Text { agent: author, .. } if *author == agent))
            .map_or(0, |i| i + 1);
        let told = (silent..self.items.len())
            .find(|i| matches!(&self.items[*i], Item::Note(note) if note.agent == agent && note.head == head));

        let key = self.runs + 1;

        if let Some(note) = told.and_then(|i| self.note_mut(i)) {
            note.add_under(&under, key);
            self.runs = key;
            return;
        }

        self.note(Note {
            under,
            ..Note::line(agent, head)
        });
    }

    /// AGENT speaks, starts or ends a turn, or left: a compaction that said 0 end is over too.
    pub(super) fn summarized(&mut self, agent: &str) {
        self.notes.summarizing.remove(agent);
    }

    /// AGENT's harness is summarizing its memory now.
    pub(crate) fn summarizing(&self, agent: &str) -> bool {
        self.notes.summarizing.contains(agent)
    }

    /// AGENT did WHAT (`joined`): several at once share a line.
    pub(super) fn note_crowd(&mut self, agent: String, what: &str) {
        let last = self.items.len().checked_sub(1);

        if let Some(note) = last
            .and_then(|last| self.note_mut(last))
            .filter(|note| note.head == what)
        {
            note.add_agent(&agent);
            return;
        }

        self.note(Note::line(agent, what));
    }
}

pub(super) fn draw_note(drawn: &mut Drawn, note: &Note, fold: &Fold<'_>, width: usize) {
    if note.level == Level::Gone {
        return;
    }

    if drawn.rows.last().is_some_and(|row| row.line.width() > 0) {
        drawn.rows.push(Row::plain(Line::default()));
    }

    let at = drawn.rows.len();

    drawn.rows.extend(note_rows(note, fold.run(note.key), width));

    if note.key > 0 {
        drawn.hits.insert(at, Hit::Run(note.key));
    }
}

/// `is done, but tests are red: TEXT`: the warning comes first, a narrow chat cuts the line's end.
fn done_head(text: &str, unproven: &str) -> String {
    // the line stays as it is: a round that still runs tells its own result
    let settled: Vec<&str> = unproven.split(", ").filter(|part| *part != "checks run").collect();
    let warning = unproven_sentence(&settled.join(", "));

    let head = if warning.is_empty() {
        "is done".to_string()
    } else {
        format!("is done, but {warning}")
    };

    format!("{head}: {text}").trim_end_matches(": ").to_string()
}

/// The rows of NOTE in WIDTH, OPEN: with what stands under a hairline.
fn note_rows(note: &Note, open: bool, width: usize) -> Vec<Row> {
    match note.level {
        Level::Gone => Vec::new(),
        Level::Turn => band_rows(note, width),
        Level::Line => {
            let mut rows = vec![Row::plain(hairline(
                format!("{} {}", note.agent, note.head).trim(),
                width,
            ))];

            if open && !note.under.is_empty() {
                let lead = [Span::raw("    ")];

                rows.extend(markdown::plain(&note.under, width, theme::muted(), &lead));
                rows.push(Row::plain(Line::default()));
            }

            rows
        }
    }
}

/// `──────── TEXT ───────…` over WIDTH.
pub(super) fn hairline(text: &str, width: usize) -> Line<'static> {
    let lead = RULE_CELLS.min(width.saturating_sub(text.width() + 2) / 2);
    let room = width.saturating_sub(lead + 3);
    let text = crate::ui::thread_card::fit(text, room);
    let rest = width.saturating_sub(lead + text.width() + 2);
    let rule = Style::default().fg(theme::pal().overlay0);

    Line::from(vec![
        Span::styled("─".repeat(lead), rule),
        Span::styled(format!(" {text} "), theme::muted()),
        Span::styled("─".repeat(rest), rule),
    ])
}

fn band_rows(note: &Note, width: usize) -> Vec<Row> {
    let style = theme::accent();
    let lead = [Span::styled(" ", style)];
    let head = format!("{} {}", note.agent, note.head);
    let first = [
        Span::styled(" ", style),
        Span::styled(head, style.add_modifier(Modifier::BOLD)),
        Span::styled("  ", style),
    ];
    let mut rows = markdown::plain_hanging(&note.text, width.saturating_sub(1), style, &first, &lead);

    if rows.is_empty() {
        rows.push(Row::plain(Line::from(first.to_vec())));
    }

    if !note.under.is_empty() {
        rows.extend(markdown::plain(&note.under, width.saturating_sub(1), style, &lead));
    }

    for row in &mut rows {
        let rest = width.saturating_sub(row.line.width());

        row.line
            .spans
            .push(Span::styled(crate::ui::padding::spaces(rest), style));
    }

    rows
}
