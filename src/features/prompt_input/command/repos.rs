//! `>mention` → `threads` → a repo → its threads. Repo rows, like the other `mention` lists the
//! latest at the bottom: `all repos` on top, threads outside git, the other repos (the latest
//! thread last), this repo at the bottom and current. 1 repo only: 0 repo menu.

use std::collections::HashMap;
use std::path::Path;

use super::{Command, Item, Kind, Level, age, matches};

/// The threads a repo row keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RepoPick {
    /// The main checkout of a repo.
    Repo(String),
    Outside,
    All,
}

impl RepoPick {
    fn keeps(&self, item: &Item) -> bool {
        match self {
            RepoPick::Repo(repo) => item.group == *repo,
            RepoPick::Outside => item.group.is_empty(),
            RepoPick::All => true,
        }
    }
}

/// A row of the repo menu.
pub(super) struct RepoRow {
    pub pick: RepoPick,
    pub name: String,
    /// `this repo · 12 · 2h`: thread count, age of the latest thread.
    pub detail: String,
}

/// The repo rows of the loaded threads; 0 `all repos` row with 1 repo.
pub(super) fn rows(command: &Command) -> Vec<RepoRow> {
    let mut groups: HashMap<&str, (usize, u64)> = HashMap::new();

    for item in &command.items {
        let entry = groups.entry(item.group.as_str()).or_default();

        entry.0 += 1;
        entry.1 = entry.1.max(item.time);
    }

    let here = command.here_repo.as_deref();
    let mut sorted: Vec<(&str, usize, u64)> = groups
        .into_iter()
        .map(|(group, (count, latest))| (group, count, latest))
        .collect();

    sorted.sort_by_key(|&(group, _, latest)| (Some(group) == here, !group.is_empty(), latest, group));

    let repos = sorted
        .iter()
        .map(|&(group, count, latest)| row(group, count, latest, Some(group) == here));

    if sorted.len() < 2 {
        return repos.collect();
    }

    let latest = command.items.iter().map(|item| item.time).max().unwrap_or(0);

    let all = RepoRow {
        pick: RepoPick::All,
        name: "all repos".into(),
        detail: counted(command.items.len(), latest),
    };

    std::iter::once(all).chain(repos).collect()
}

fn row(group: &str, count: usize, latest: u64, here: bool) -> RepoRow {
    let (pick, name) = if group.is_empty() {
        (RepoPick::Outside, "outside git".to_string())
    } else {
        (RepoPick::Repo(group.to_string()), repo_name(group))
    };

    let detail = if here {
        format!("this repo · {}", counted(count, latest))
    } else {
        counted(count, latest)
    };

    RepoRow { pick, name, detail }
}

fn counted(count: usize, latest: u64) -> String {
    match age(latest) {
        ago if ago.is_empty() => count.to_string(),
        ago => format!("{count} · {ago}"),
    }
}

/// The dir name of the repo at PATH.
pub(super) fn repo_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_string(), |name| name.to_string_lossy().into_owned())
}

/// Names of the repo rows, for the menu filter.
pub(super) fn names(command: &Command) -> Vec<(usize, String)> {
    rows(command).into_iter().map(|row| row.name).enumerate().collect()
}

/// `matches` of the items the picked repo keeps (0 pick: every item).
pub(super) fn visible(command: &Command, query: &str) -> Vec<usize> {
    let mut order = matches(&command.items, query);

    if let Some(pick) = &command.repo {
        order.retain(|&i| pick.keeps(&command.items[i]));
    }

    order
}

/// The current repo row (for Q) picked: its threads open.
pub(super) fn open(query: &str, command: &mut Command) {
    let depth = super::depth(command);
    let mut rows = rows(command);

    let Some(&i) = super::menu(Level::Repos, query, command).get(command.cursor[depth]) else {
        return;
    };

    command.cursor[depth] = i;
    command.repo = Some(rows.swap_remove(i).pick);
    command.path.push(Level::Items(Kind::Threads));
    super::set_items(command);
}

/// 1 repo (or 0 threads) once the threads are read: the repo menu gives way to the threads.
pub(super) fn skip_single(command: &mut Command) {
    if command.path.last() != Some(&Level::Repos) || command.loading || rows(command).len() > 1 {
        return;
    }

    command.path.pop();
    command.path.push(Level::Items(Kind::Threads));
    command.repo = None;
    super::set_items(command);
}

/// The items dropdown's label: `threads › codehead` (a repo picked), else None.
pub(super) fn items_label(command: &Command) -> Option<String> {
    match command.repo.as_ref()? {
        RepoPick::Repo(repo) => Some(format!("threads › {}", repo_name(repo))),
        RepoPick::Outside => Some("threads › outside git".into()),
        RepoPick::All => Some("threads › all repos".into()),
    }
}

/// The detail of thread ITEM: with its repo in front under `all repos`.
pub(super) fn item_detail(command: &Command, item: &Item) -> String {
    if command.repo != Some(RepoPick::All) || item.group.is_empty() {
        return item.detail.clone();
    }

    format!("{} · {}", repo_name(&item.group), item.detail)
}

/// The widest repo row: name + detail + room for the frame and the `›`.
pub(super) fn width(command: &Command) -> usize {
    use unicode_width::UnicodeWidthStr;

    rows(command)
        .iter()
        .map(|row| row.name.width() + row.detail.width())
        .max()
        .unwrap_or(16)
        + 8
}

/// Columns the repo in front of each thread's detail adds under `all repos` (`item_detail`).
pub(super) fn detail_width(command: &Command) -> usize {
    use unicode_width::UnicodeWidthStr;

    if command.repo != Some(RepoPick::All) {
        return 0;
    }

    command
        .items
        .iter()
        .filter(|item| !item.group.is_empty())
        .map(|item| repo_name(&item.group).width() + 3)
        .max()
        .unwrap_or(0)
}
