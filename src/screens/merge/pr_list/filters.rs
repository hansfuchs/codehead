//! What the PR list keeps: 1 pick per filter line (provider, space, scope, state, repo, author)
//! and a window of days on the last line (updated: from, to).
//! A line's choices come from the PRs the lines above it keep: the repos of the picked space, the
//! authors of the picked repo. A picked repo / author / org stays a choice with 0 PRs too, so a
//! change of a line above never drops a pick without a trace.

use serde::{Deserialize, Serialize};

use super::Entry;
use crate::infra::gh::{Item, Provider, State};
use crate::ui::date_picker::Day;

/// Who reads the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Meta {
    /// The viewer's logins (1 per provider).
    pub me: Vec<String>,
    /// The orgs (GitLab: top-level groups) the viewer belongs to.
    pub orgs: Vec<String>,
    /// GitHub and GitLab both answered: the provider line shows.
    pub both: bool,
    /// Orgs the token has 0 access to (SAML SSO).
    pub blocked: Vec<String>,
    /// The searches of the last read that failed: their errors (their PRs are missing).
    pub failed: Vec<String>,
    /// A thread's list (`scoped.rs`): the lines whose pick can change its rows (None: every line).
    pub(super) lines: Option<Vec<Line>>,
}

impl Meta {
    pub(super) fn is_me(&self, login: &str) -> bool {
        self.me.iter().any(|mine| mine.eq_ignore_ascii_case(login))
    }

    fn is_org(&self, owner: &str) -> bool {
        self.orgs.iter().any(|org| org.eq_ignore_ascii_case(owner))
    }
}

/// `owner/repo` (GitLab: `group/sub/project`): the account or top-level group.
pub(super) fn owner(repo: &str) -> &str {
    repo.split('/').next().unwrap_or(repo)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Scope {
    #[default]
    Mine,
    Assigned,
    Review,
    Involves,
    All,
}

impl Scope {
    const ALL: [Scope; 5] = [Scope::Mine, Scope::Assigned, Scope::Review, Scope::Involves, Scope::All];

    fn label(self) -> &'static str {
        match self {
            Scope::Mine => "mine",
            Scope::Assigned => "assigned to me",
            Scope::Review => "review requested",
            Scope::Involves => "involves me",
            Scope::All => "all",
        }
    }

    fn keeps(self, item: &Item, meta: &Meta) -> bool {
        let mine = || meta.is_me(&item.author);
        let assigned = || item.assignees.iter().any(|login| meta.is_me(login));
        let review = || item.requested.iter().any(|login| meta.is_me(login));

        match self {
            Scope::Mine => mine(),
            Scope::Assigned => assigned(),
            Scope::Review => review(),
            Scope::Involves => item.involved || mine() || assigned() || review(),
            Scope::All => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum StateTab {
    #[default]
    Open,
    Merged,
    Closed,
    All,
}

impl StateTab {
    const ALL: [StateTab; 4] = [StateTab::Open, StateTab::Merged, StateTab::Closed, StateTab::All];

    fn keeps(self, state: State) -> bool {
        match self {
            StateTab::All => true,
            StateTab::Open => matches!(state, State::Open | State::Draft),
            StateTab::Merged => state == State::Merged,
            StateTab::Closed => state == State::Closed,
        }
    }

    fn label(self) -> &'static str {
        match self {
            StateTab::All => "all",
            StateTab::Open => "open",
            StateTab::Merged => "merged",
            StateTab::Closed => "closed",
        }
    }
}

/// Whose repos: the viewer's account, 1 of their orgs, repos of others, every repo.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Space {
    #[default]
    Personal,
    Org(String),
    Other,
    All,
}

impl Space {
    fn keeps(&self, item: &Item, meta: &Meta) -> bool {
        let owner = owner(&item.pr.repo);

        match self {
            Space::Personal => meta.is_me(owner),
            Space::Org(org) => org.eq_ignore_ascii_case(owner),
            Space::Other => !meta.is_me(owner) && !meta.is_org(owner),
            Space::All => true,
        }
    }
}

/// A filter line, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Line {
    Provider,
    Space,
    Scope,
    State,
    Repo,
    Author,
    /// 0 choices: the 2 date fields of the window (`window.rs`).
    Updated,
}

impl Line {
    /// The lines that show: the provider line only with 2 providers.
    pub(super) fn shown(meta: &Meta) -> Vec<Line> {
        if let Some(lines) = &meta.lines {
            return lines.clone();
        }

        let all = [
            Line::Provider,
            Line::Space,
            Line::Scope,
            Line::State,
            Line::Repo,
            Line::Author,
            Line::Updated,
        ];

        all.into_iter()
            .filter(|line| *line != Line::Provider || meta.both)
            .collect()
    }

    /// The text before the line's choices, 1 width for every line.
    pub(super) fn lead(self) -> &'static str {
        match self {
            Line::Provider => "provider",
            Line::Space => "space   ",
            Line::Scope => "scope   ",
            Line::State => "state   ",
            Line::Repo => "repo    ",
            Line::Author => "author  ",
            Line::Updated => "updated ",
        }
    }
}

/// 1 choice of a line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Choice {
    Provider(Option<Provider>),
    Space(Space),
    Scope(Scope),
    State(StateTab),
    Repo(Option<String>),
    Author(Option<String>),
    /// The window: its 1st day, its last day.
    Updated(Option<Day>, Option<Day>),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Filters {
    pub provider: Option<Provider>,
    pub space: Space,
    pub scope: Scope,
    pub state: StateTab,
    pub repo: Option<String>,
    pub author: Option<String>,
    /// The window's 1st day: PRs with their last activity before it are out.
    pub from: Option<Day>,
    /// The window's last day: PRs with their last activity after it are out.
    pub to: Option<Day>,
}

impl Filters {
    /// ITEM passes every line above BEFORE (None: every line).
    fn passes(&self, item: &Item, meta: &Meta, before: Option<Line>) -> bool {
        let on = |line: Line| before.is_none_or(|limit| line < limit);
        let provider = !meta.both || self.provider.is_none_or(|provider| provider == item.provider);
        let repo = self.repo.as_ref().is_none_or(|repo| *repo == item.pr.repo);
        let author = self.author.as_ref().is_none_or(|author| *author == item.author);

        (!on(Line::Provider) || provider)
            && (!on(Line::Space) || self.space.keeps(item, meta))
            && (!on(Line::Scope) || self.scope.keeps(item, meta))
            && (!on(Line::State) || self.state.keeps(item.state))
            && (!on(Line::Repo) || repo)
            && (!on(Line::Author) || author)
            && (!on(Line::Updated) || self.in_window(item.updated))
    }

    /// The local day of unix second UPDATED lies in the window (both days count).
    fn in_window(&self, updated: u64) -> bool {
        if self.from.is_none() && self.to.is_none() {
            return true;
        }

        let day = Day::of(updated);

        self.from.is_none_or(|from| day >= from) && self.to.is_none_or(|to| day <= to)
    }

    /// DAY (None: 0 limit) in the window's field (0: from, else: to). A window that ends before
    /// it starts: the other field moves to DAY too (a window of 1 day).
    pub(super) fn set_day(&mut self, field: usize, day: Option<Day>) {
        if field == 0 {
            self.from = day;
        } else {
            self.to = day;
        }

        if let (Some(from), Some(to), Some(day)) = (self.from, self.to, day)
            && from > to
        {
            self.from = Some(day);
            self.to = Some(day);
        }
    }

    pub(super) fn keeps(&self, item: &Item, meta: &Meta) -> bool {
        self.passes(item, meta, None)
    }

    /// The GitHub search of the PRs these filters show (true: its PRs involve the viewer): a
    /// full read runs it first, the list shows its PRs in ~1 s. None: the filters keep too many
    /// PRs for 1 small search (every scope, every space).
    pub(super) fn search(&self) -> Option<(String, bool)> {
        if self.provider == Some(Provider::GitLab) {
            return None;
        }

        let scope = match self.scope {
            Scope::Mine => Some("author:@me"),
            Scope::Assigned => Some("assignee:@me"),
            Scope::Review => Some("review-requested:@me"),
            Scope::Involves => Some("involves:@me"),
            Scope::All => None,
        };

        let space = match &self.space {
            Space::Org(org) => Some(format!("org:{org}")),
            _ => None,
        };

        if scope.is_none() && space.is_none() && self.repo.is_none() {
            return None;
        }

        let state = match self.state {
            StateTab::Open => Some("is:open"),
            StateTab::Merged => Some("is:merged"),
            StateTab::Closed => Some("is:closed is:unmerged"),
            StateTab::All => None,
        };

        let repo = self.repo.as_ref().map(|repo| format!("repo:{repo}"));
        let author = self.author.as_ref().map(|author| format!("author:{author}"));
        let words: Vec<String> = [
            scope.map(str::to_string),
            space,
            state.map(str::to_string),
            repo,
            author,
        ]
        .into_iter()
        .flatten()
        .collect();
        let involved = matches!(self.scope, Scope::Mine | Scope::Involves);

        Some((format!("{} is:pr sort:updated-desc", words.join(" ")), involved))
    }

    /// The pick of LINE.
    pub(super) fn current(&self, line: Line) -> Choice {
        match line {
            Line::Provider => Choice::Provider(self.provider),
            Line::Space => Choice::Space(self.space.clone()),
            Line::Scope => Choice::Scope(self.scope),
            Line::State => Choice::State(self.state),
            Line::Repo => Choice::Repo(self.repo.clone()),
            Line::Author => Choice::Author(self.author.clone()),
            Line::Updated => Choice::Updated(self.from, self.to),
        }
    }

    /// CHOICE picked. The repos belong to a provider and a space, the authors to a repo: a new
    /// pick above them puts them back on "all".
    pub(super) fn set(&mut self, choice: Choice) {
        match choice {
            Choice::Provider(provider) => {
                self.provider = provider;
                self.repo = None;
                self.author = None;
            }
            Choice::Space(space) => {
                self.space = space;
                self.repo = None;
                self.author = None;
            }
            Choice::Scope(scope) => self.scope = scope,
            Choice::State(state) => self.state = state,
            Choice::Repo(repo) => {
                self.repo = repo;
                self.author = None;
            }
            Choice::Author(author) => self.author = author,
            Choice::Updated(from, to) => (self.from, self.to) = (from, to),
        }
    }

    /// The repo names show without their owner: 1 owner picked.
    pub(super) fn short_repos(&self) -> bool {
        matches!(self.space, Space::Personal | Space::Org(_))
    }

    /// The choices of LINE with their labels, the pick among them.
    pub(super) fn choices(&self, line: Line, entries: &[Entry], meta: &Meta) -> Vec<(String, Choice)> {
        let kept = entries
            .iter()
            .map(|entry| &entry.item)
            .filter(|item| self.passes(item, meta, Some(line)));

        match line {
            Line::Provider => [None, Some(Provider::GitHub), Some(Provider::GitLab)]
                .into_iter()
                .map(|provider| {
                    let label = provider.map_or("all", Provider::label);

                    (label.to_string(), Choice::Provider(provider))
                })
                .collect(),
            Line::Space => self.spaces(kept, meta),
            Line::Scope => Scope::ALL
                .into_iter()
                .map(|scope| (scope.label().to_string(), Choice::Scope(scope)))
                .collect(),
            Line::State => StateTab::ALL
                .into_iter()
                .map(|state| (state.label().to_string(), Choice::State(state)))
                .collect(),
            Line::Repo => self.repos(kept),
            Line::Author => self.authors(kept),
            Line::Updated => Vec::new(),
        }
    }

    /// personal, the orgs with PRs (latest activity first), other (repos of others), all.
    fn spaces<'items>(&self, kept: impl Iterator<Item = &'items Item>, meta: &Meta) -> Vec<(String, Choice)> {
        let items: Vec<&Item> = kept.collect();

        let picked = match &self.space {
            Space::Org(org) => Some(org.as_str()),
            _ => None,
        };

        let mut orgs = ranked(
            items.iter().copied().filter(|item| meta.is_org(owner(&item.pr.repo))),
            |item| owner(&item.pr.repo),
            picked,
        );

        orgs.sort_by(|left, right| right.latest.cmp(&left.latest).then_with(|| left.name.cmp(&right.name)));
        let other = items.iter().any(|item| Space::Other.keeps(item, meta)) || self.space == Space::Other;
        let mut out = vec![("personal".to_string(), Choice::Space(Space::Personal))];

        out.extend(
            orgs.into_iter()
                .map(|org| (org.name.clone(), Choice::Space(Space::Org(org.name)))),
        );

        if other {
            out.push(("other".into(), Choice::Space(Space::Other)));
        }

        out.push(("all".into(), Choice::Space(Space::All)));

        out
    }

    /// all, the repos with PRs (latest activity first), each with its count.
    fn repos<'items>(&self, kept: impl Iterator<Item = &'items Item>) -> Vec<(String, Choice)> {
        let mut repos = ranked(kept, |item| &item.pr.repo, self.repo.as_deref());

        repos.sort_by(|left, right| right.latest.cmp(&left.latest).then_with(|| left.name.cmp(&right.name)));
        let short = self.short_repos();
        let mut out = vec![("all".to_string(), Choice::Repo(None))];

        out.extend(repos.into_iter().map(|repo| {
            let label = format!("{} {}", repo_label(&repo.name, short), repo.count);

            (label, Choice::Repo(Some(repo.name)))
        }));

        out
    }

    /// all, the authors of the PRs (most PRs first), each with their count.
    fn authors<'items>(&self, kept: impl Iterator<Item = &'items Item>) -> Vec<(String, Choice)> {
        let mut authors = ranked(kept, |item| &item.author, self.author.as_deref());

        authors.sort_by(|left, right| right.count.cmp(&left.count).then_with(|| left.name.cmp(&right.name)));
        let mut out = vec![("all".to_string(), Choice::Author(None))];

        out.extend(authors.into_iter().map(|author| {
            (
                format!("{} {}", author.name, author.count),
                Choice::Author(Some(author.name)),
            )
        }));

        out
    }
}

/// REPO as a row and a choice show it. SHORT: 0 owner (1 owner picked).
pub(super) fn repo_label(repo: &str, short: bool) -> &str {
    match repo.split_once('/') {
        Some((_, name)) if short => name,
        _ => repo,
    }
}

/// A name among the PRs: how many PRs have it, their latest activity.
struct Ranked {
    name: String,
    count: usize,
    latest: u64,
}

/// The names of ITEMS (NAME of each), counted. PICKED: among them with 0 PRs too.
fn ranked<'items>(
    items: impl Iterator<Item = &'items Item>,
    name: impl Fn(&'items Item) -> &'items str,
    picked: Option<&str>,
) -> Vec<Ranked> {
    let mut out: Vec<Ranked> = Vec::new();

    for item in items {
        let name = name(item);

        match out.iter_mut().find(|known| known.name == name) {
            Some(known) => {
                known.count += 1;
                known.latest = known.latest.max(item.updated);
            }
            None => out.push(Ranked {
                name: name.to_string(),
                count: 1,
                latest: item.updated,
            }),
        }
    }

    if let Some(picked) = picked
        && !out.iter().any(|known| known.name == picked)
    {
        out.push(Ranked {
            name: picked.to_string(),
            count: 0,
            latest: 0,
        });
    }

    out
}
