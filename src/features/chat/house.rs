//! codehead's own checks after a turn (`Kind::Checks`): 1 new item per round, so 0 row further up changes.

use super::note_words::red_words;
use super::{Item, Level, Note, Thread};
use crate::engine::checks::{Kind, Run, State};

#[derive(Clone, Debug, Default)]
pub(crate) struct House {
    pub started: u64,
    /// 0: it runs, or its host ended first.
    pub ended: u64,
    pub running: Vec<Kind>,
    pub runs: Vec<Run>,
    /// A file changed while it ran: it checked a mix.
    pub moved: bool,
    /// An edit came after it.
    pub stale: bool,
    pub pid: u32,
    /// Its fold keys: the green row, then 1 per run.
    pub key: usize,
}

impl House {
    pub(crate) fn is_running(&self) -> bool {
        self.ended == 0
    }

    /// A round without its end: its host is gone.
    pub(crate) fn is_lost(&self) -> bool {
        self.ended > 0 && self.runs.is_empty() || self.is_running() && !self.host_lives()
    }

    /// Its host still runs: 0 later process with the same pid.
    fn host_lives(&self) -> bool {
        // the machine's start is known to the second, and the clock can be set
        let slack = 60_000;
        let later = |started| started > self.started + slack;

        crate::engine::checks::alive(self.pid) && !crate::infra::process_environ::started(self.pid).is_some_and(later)
    }

    pub(crate) fn red(&self) -> impl Iterator<Item = (usize, &Run)> {
        self.runs.iter().enumerate().filter(|(_, run)| run.state == State::Fail)
    }

    /// `lint is red`, `lint and tests are red`: the band's 2nd line.
    fn red_sentence(&self) -> String {
        let names: Vec<&str> = self.red().map(|(_, run)| run.kind.label()).collect();
        if self.moved || names.is_empty() {
            return String::new();
        }

        red_words(&names)
    }
}

const STILL: &str = "codehead is still checking";

impl Thread {
    /// A round started (RUNNING) or ended (RUNS) at TS, in host PID.
    pub(super) fn record_checks(&mut self, ts: u64, (running, runs, moved): (&[Kind], &[Run], bool), pid: u32) {
        let open = self
            .items
            .iter()
            .rposition(|item| matches!(item, Item::House(house) if house.is_running()));

        if !running.is_empty() {
            self.end_house(open, ts);
            self.runs += 1;
            self.items.push(Item::House(Box::new(House {
                started: ts,
                running: running.to_vec(),
                pid,
                key: self.runs,
                ..House::default()
            })));
            self.checks_band(STILL);
            return;
        }

        let at = open.unwrap_or_else(|| {
            self.items.push(Item::House(Box::new(House {
                started: ts,
                pid,
                ..House::default()
            })));
            self.items.len() - 1
        });

        let key = self.runs + 1;

        self.runs += 1 + runs.len();
        self.fresh.push(at);

        let Some(Item::House(house)) = self.item_mut(at) else {
            return;
        };

        house.ended = ts;
        house.runs = runs.to_vec();
        house.moved = moved;
        house.key = key;

        let sentence = house.red_sentence();

        self.checks_band(&sentence);
    }

    /// A start while round AT runs: its host ended before it did.
    fn end_house(&mut self, at: Option<usize>, ts: u64) {
        if let Some(Item::House(house)) = at.and_then(|at| self.item_mut(at)) {
            house.ended = ts;
        }
    }

    /// The open bands tell SENTENCE of the checks (empty: 0 word of them).
    fn checks_band(&mut self, sentence: &str) {
        let first = self.items.iter().position(|item| open_band(item).is_some());
        let Some(first) = first else {
            return;
        };

        self.touched.set(self.touched.get().min(first));

        for note in self.items.iter_mut().filter_map(open_band_mut) {
            note.under = with_checks(&note.under, sentence);
        }
    }

    /// An edit landed: the rounds before it are older than the files.
    pub(super) fn house_stale(&mut self, at: &[usize]) {
        for &i in at {
            self.item_mut(i)
                .and_then(house_mut)
                .into_iter()
                .for_each(|house| house.stale = true);
        }
    }
}

fn open_band(item: &Item) -> Option<&Note> {
    match item {
        Item::Note(note) if note.level == Level::Turn && !note.retry => Some(note),
        _ => None,
    }
}

fn open_band_mut(item: &mut Item) -> Option<&mut Note> {
    match item {
        Item::Note(note) if note.level == Level::Turn && !note.retry => Some(note),
        _ => None,
    }
}

fn house_mut(item: &mut Item) -> Option<&mut House> {
    match item {
        Item::House(house) => Some(house),
        _ => None,
    }
}

/// UNDER without what it said of the checks, with SENTENCE.
fn with_checks(under: &str, sentence: &str) -> String {
    let kinds = [
        Kind::Test,
        Kind::Lint,
        Kind::Types,
        Kind::Format,
        Kind::Secrets,
        Kind::Deps,
    ]
    .map(Kind::label);

    // `lint, types and tests are red`: its first names are parts of their own
    let of_checks = |part: &&str| {
        kinds.contains(part)
            || matches!(
                *part,
                STILL | "the checks are older than the last edit" | "no check has run yet"
            )
            || part.ends_with(" is red")
            || part.ends_with(" are red")
    };

    under
        .split(", ")
        .filter(|part| !part.is_empty() && !of_checks(part))
        .chain(Some(sentence).filter(|sentence| !sentence.is_empty()))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
#[path = "chat_house_tests.rs"]
mod tests;
