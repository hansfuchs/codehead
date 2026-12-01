//! The list of 1 thread's PRs (the thread view's merge tab): the host gives it the PRs, 0 read
//! of the providers, 0 filter pick on the disk. Its filters start on the thread's scope (every
//! space, every state) and on the viewer as the author; a filter line shows only when its pick
//! can change the rows (2 authors: the author line). 0 scope line: a PR's read has 0 assignees.

use std::collections::BTreeSet;

use super::filters::{Filters, Line, Scope, Space, StateTab, owner};
use super::{Entry, Item, Meta, PrList, State, gh};

/// Seconds of a day: 2 PRs a day apart give the line `updated` a use.
const DAY: u64 = 86_400;

impl PrList {
    /// The list of a thread's PRs, 0 PRs yet (`set_scope` brings them).
    pub(crate) fn scoped() -> PrList {
        let mut list = PrList {
            auto_author: true,
            ..PrList::default()
        };

        list.read.cached = true;
        list.bar.picked = every();

        list
    }

    /// The thread's PRs are ITEMS, read by the viewer ME.
    pub(crate) fn set_scope(&mut self, items: Vec<Item>, me: Option<String>) {
        let entries: Vec<Entry> = items.into_iter().map(|item| Entry { item, thread: None }).collect();
        let me: Vec<String> = me.into_iter().collect();

        if entries == self.entries && me == self.meta.me {
            return;
        }

        self.version += 1;
        self.entries = entries;
        self.meta = Meta { me, ..Meta::default() };
        self.meta.orgs = owners(&self.entries, &self.meta);

        // the viewer's PRs first (0 own PR in the thread: every author)
        if self.auto_author {
            let mine = self.entries.iter().map(|entry| &entry.item.author);

            self.bar.picked.author = mine.into_iter().find(|author| self.meta.is_me(author)).cloned();
        }

        let lines = lines(&self.entries);

        self.bar.line = self.bar.line.filter(|line| *line < lines.len());
        self.meta.lines = Some(lines);
    }

    /// `[ ]`: DELTA rows on from the PR the host shows. The PR there, if it is another one.
    pub(crate) fn step(&mut self, delta: isize) -> Option<gh::PrRef> {
        let shown = self.shown();
        let last = shown.len().checked_sub(1)?;
        let from = self
            .opened
            .as_ref()
            .and_then(|opened| shown.iter().position(|&i| self.entries[i].item.pr == *opened));
        let to = from.unwrap_or(self.cursor).saturating_add_signed(delta).min(last);

        if from == Some(to) {
            return None;
        }

        self.cursor = to;
        self.free = false;

        self.picked()
    }

    /// PR gets the cursor. The filters keep it out: every PR of the thread shows again.
    pub(crate) fn reveal(&mut self, pr: &gh::PrRef) {
        let row = |list: &PrList| list.shown().iter().position(|&i| list.entries[i].item.pr == *pr);

        if row(self).is_none() {
            self.auto_author = false;
            self.bar.picked = every();
        }

        if let Some(at) = row(self) {
            self.cursor = at;
            self.free = false;
        }
    }
}

/// The picks that keep every PR of the thread.
fn every() -> Filters {
    Filters {
        space: Space::All,
        scope: Scope::All,
        state: StateTab::All,
        ..Filters::default()
    }
}

/// The owners of the PRs' repos but the viewer: a choice each on the space line.
fn owners(entries: &[Entry], meta: &Meta) -> Vec<String> {
    let all: BTreeSet<&str> = entries.iter().map(|entry| owner(&entry.item.pr.repo)).collect();

    all.into_iter()
        .filter(|name| !meta.is_me(name))
        .map(str::to_string)
        .collect()
}

/// How many different KEYs the PRs have.
fn kinds<Key: Ord>(entries: &[Entry], key: impl Fn(&Item) -> Key) -> usize {
    entries
        .iter()
        .map(|entry| key(&entry.item))
        .collect::<BTreeSet<Key>>()
        .len()
}

/// The filter lines with a use for these PRs.
fn lines(entries: &[Entry]) -> Vec<Line> {
    let state = |item: &Item| match item.state {
        State::Open | State::Draft => 0,
        State::Merged => 1,
        State::Closed => 2,
    };

    let uses = [
        (Line::Space, kinds(entries, |item| owner(&item.pr.repo).to_string()) > 1),
        (Line::State, kinds(entries, state) > 1),
        (Line::Repo, kinds(entries, |item| item.pr.repo.clone()) > 1),
        (Line::Author, kinds(entries, |item| item.author.clone()) > 1),
        (Line::Updated, kinds(entries, |item| item.updated / DAY) > 1),
    ];

    uses.into_iter()
        .filter(|(_, used)| *used)
        .map(|(line, _)| line)
        .collect()
}
