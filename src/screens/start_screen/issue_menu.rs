//! The issue row of the task screen: an issue with a thread opens that thread, another fills the task.

use std::path::PathBuf;

use super::{App, KeyCode, KeyEvent, KeyModifiers, Reads, WhereMenu, dropdown, fuzzy};
use crate::domain::issues::Pick;
use crate::infra::trackers::Issue;

/// A list read: the open issues (or why the read failed), the ids of those with a thread.
type IssueRead = (Result<Vec<Issue>, String>, Vec<String>);

/// The issue row's state: the picker, the list read, the issue picked for the task.
#[derive(Default)]
pub(super) struct IssueState {
    pub(super) menu: Option<WhereMenu>,
    /// The repo the list belongs to, the list (or why the read failed).
    pub(super) list: Option<(PathBuf, Result<Vec<Issue>, String>)>,
    /// Ids of the listed issues whose chain has a thread.
    pub(super) with_thread: Vec<String>,
    pub(super) list_reads: Reads<PathBuf, IssueRead>,
    /// Issue fetches (text, comments, images): by repo and issue id.
    pub(super) fetch_reads: Reads<(PathBuf, String), Result<Pick, String>>,
    /// The issue the task comes from: the thread start attaches it.
    pub(super) pick: Option<Pick>,
}

impl App {
    /// The issue row below the repo row: a repo with a tracker only.
    pub(super) fn issue_row_shown(&self) -> bool {
        self.cfg
            .repo
            .as_ref()
            .is_some_and(|repo| crate::infra::trackers::configured(repo))
    }

    /// Enter on the issue row, `>issue`: the picker opens, the list reads in the background.
    pub(super) fn open_issues(&mut self) {
        let Some(repo) = self.cfg.repo.clone() else {
            return;
        };

        if !crate::infra::trackers::configured(&repo) {
            self.toast("0 tracker: write .codehead/tracker.toml", true);
            return;
        }

        if self.issues.list.as_ref().is_some_and(|list| list.0 != repo) {
            self.issues.list = None;
        }

        self.issues.list_reads.forget(&repo);
        self.issues.list_reads.request(repo.clone(), move || read_issues(&repo));
        self.issues.menu = Some(WhereMenu {
            cursor: 0,
            offset: 0,
            query: String::new(),
        });
    }

    /// The listed issues.
    pub(super) fn issue_list(&self) -> &[Issue] {
        match &self.issues.list {
            Some((_, Ok(list))) => list,
            _ => &[],
        }
    }

    /// Rows of the picker for QUERY: indexes into the list, the best match on top.
    pub(super) fn issue_rows(&self, query: &str) -> Vec<usize> {
        let all = self.issue_list();
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            return (0..all.len()).collect();
        }

        let mut scored: Vec<(i64, usize)> = all
            .iter()
            .enumerate()
            .filter_map(|(i, issue)| fuzzy(&needle, &format!("{} {}", issue.id, issue.title)).map(|score| (score, i)))
            .collect();

        scored.sort_unstable_by_key(|&(score, i)| (std::cmp::Reverse(score), i));

        scored.into_iter().map(|(_, i)| i).collect()
    }

    /// Keys of the open picker: ↑↓ move, type: filter, enter: pick, esc: close.
    pub(super) fn issue_key(&mut self, key: KeyEvent) {
        let Some(current) = self.issues.menu.as_ref().map(|menu| menu.query.clone()) else {
            return;
        };

        let rows = self.issue_rows(&current);
        let typed = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);
        let mut query = None;

        let Some(menu) = self.issues.menu.as_mut() else {
            return;
        };

        let keys = crate::ui::list_nav::Keys::All;

        if let Some(cursor) = crate::ui::list_nav::key(&key, menu.cursor, rows.len(), dropdown::MAX_ROWS, keys) {
            menu.cursor = cursor;
            return;
        }

        let cursor = menu.cursor;

        if key.code == KeyCode::Enter
            && let Some(&i) = rows.get(cursor)
        {
            self.pick_issue(i);
            return;
        }

        match key.code {
            KeyCode::Esc => self.issues.menu = None,
            KeyCode::Backspace | KeyCode::Char('u' | 'w' | 'h')
                if { super::where_menu::delete_from_query(key, &current, &mut query) } => {}
            KeyCode::Char(character) if typed => query = Some(format!("{current}{character}")),
            _ => {}
        }

        if let Some(edited) = query {
            self.issues.menu = Some(WhereMenu {
                cursor: 0,
                offset: 0,
                query: edited,
            });
        }
    }

    /// Issue I of the list: its thread opens (the newest of its chain), else its fetch starts.
    pub(super) fn pick_issue(&mut self, i: usize) {
        let Some(issue) = self.issue_list().get(i).cloned() else {
            return;
        };

        let Some(repo) = self.cfg.repo.clone() else {
            return;
        };

        self.issues.menu = None;

        if let Some(card) = self.issue_thread(&repo, &issue.id) {
            self.open_card(&card);
            return;
        }

        let id = issue.id.clone();

        self.toast(format!("reading issue {id}…"), false);
        let key = (repo, id);

        self.issues.fetch_reads.forget(&key);
        self.issues
            .fetch_reads
            .request(key.clone(), move || crate::domain::issues::fetch(&key.0, &key.1));
    }

    /// The newest thread card of the chain issue ID of REPO attaches to.
    fn issue_thread(&self, repo: &std::path::Path, id: &str) -> Option<crate::ui::thread_card::Card> {
        let link = crate::domain::issues::of_issue(repo, id)?;

        self.thread_list
            .tlist
            .cards
            .iter()
            .filter(|card| card.chain() == link.chain)
            .max_by_key(|card| card.activity)
            .cloned()
    }

    /// The reads of the issue row in. True: a redraw is due.
    pub(super) fn poll_issues(&mut self) -> bool {
        let mut dirty = false;
        let current = self.cfg.repo.clone();
        let lists = self.issues.list_reads.poll().into_iter();
        let fetches = self.issues.fetch_reads.poll().into_iter();

        for (repo, (list, with_thread)) in lists.filter(|(repo, _)| current.as_ref() == Some(repo)) {
            self.issues.list = Some((repo, list));
            self.issues.with_thread = with_thread;
            dirty = true;
        }

        for (_, fetched) in fetches.filter(|((repo, _), _)| current.as_ref() == Some(repo)) {
            match fetched {
                Ok(pick) => self.apply_issue(pick),
                Err(error) => self.toast(format!("issue: {error}"), true),
            }

            dirty = true;
        }

        dirty
    }

    /// PICK fills the task: title, text (the prompt), the branch of the tracker. A task typed before stays as a draft.
    pub(super) fn apply_issue(&mut self, pick: Pick) {
        let from_issue = self.issues.pick.as_ref().is_some_and(|old| {
            self.compose.title.text() == old.issue.title.trim() && self.compose.prompt.text() == old.task
        });
        if !from_issue && !self.keep_draft() {
            return;
        }

        self.compose.title.set_text(pick.issue.title.trim());
        self.compose.prompt.set_text(&pick.task);
        self.toast(format!("issue {}: task filled", pick.issue.id), false);
        self.issues.pick = Some(pick);
    }

    /// The branch of the picked issue (the tracker's own, else `<prefix>/<id>-<slug>`).
    pub(super) fn issue_branch(&self) -> Option<String> {
        let pick = self.issues.pick.as_ref()?;

        Some(crate::infra::trackers::branch_name(&pick.issue, &self.cfg.prefix))
    }

    /// The issue chip's value: the picked issue, else `pick`.
    pub(super) fn issue_chip_text(&self) -> (String, String) {
        match &self.issues.pick {
            Some(pick) => (
                format!("{} {}", pick.kind.label(), pick.issue.id),
                pick.issue.title.clone(),
            ),
            None => ("none".to_string(), "enter: pick an issue · >issue".to_string()),
        }
    }

    /// The open picker below the issue chip: `●` marks an issue with a thread (enter opens it).
    pub(super) fn draw_issue_menu(&mut self, frame: &mut super::Frame, bounds: super::Rect) {
        let Some((query, cursor, offset)) = self
            .issues
            .menu
            .as_ref()
            .map(|menu| (menu.query.clone(), menu.cursor, menu.offset))
        else {
            return;
        };

        let rows = self.issue_rows(&query);
        let items = issue_items(self.issue_list(), &rows, &self.issues.with_thread);
        let width = items
            .iter()
            .map(|row| super::UnicodeWidthStr::width(row.text.as_str()) + row.detail.len() + 8)
            .max()
            .unwrap_or(0)
            .clamp(48, 96) as u16;
        let Some(area) = dropdown::place(self.preview.regions.issue_chip, width, rows.len(), bounds, false) else {
            return;
        };

        let cursor = cursor.min(rows.len().saturating_sub(1));
        let (label, note, empty) = issue_labels(self, &query, rows.len());
        let list = dropdown::List {
            label: &label,
            note: &note,
            rows: &items,
            cursor,
            offset,
            empty: &empty,
        };
        let (offset, drawn) = dropdown::list(frame, area, list);

        if let Some(menu) = self.issues.menu.as_mut() {
            menu.cursor = cursor;
            menu.offset = offset;
        }

        self.preview.regions.issue_rows = drawn.iter().map(|&(row, j)| (row, rows[j])).collect();
    }
}

fn issue_items(all: &[Issue], rows: &[usize], with_thread: &[String]) -> Vec<dropdown::Row> {
    rows.iter()
        .map(|&i| {
            let issue = &all[i];
            let mark = if with_thread.contains(&issue.id) { "●" } else { " " };

            dropdown::Row {
                text: format!("{mark} {} {}", issue.id, issue.title),
                detail: issue.state.clone(),
                ..Default::default()
            }
        })
        .collect()
}

/// Label, note, empty text of the picker.
fn issue_labels(app: &App, query: &str, count: usize) -> (String, String, String) {
    let label = if query.is_empty() {
        "issues".to_string()
    } else {
        format!("issues › {query}")
    };

    let repo = app.cfg.repo.clone().unwrap_or_default();
    let reading = app.issues.list_reads.waiting(&repo);

    let note = if reading {
        "reading…".to_string()
    } else {
        format!("{count} · ● has thread")
    };

    let empty = match &app.issues.list {
        Some((_, Err(error))) => error.clone(),
        _ if reading => "reading…".to_string(),
        _ => "0 open issues".to_string(),
    };

    (label, note, empty)
}

/// The open issues of REPO's tracker, the ids of those with a thread.
fn read_issues(repo: &std::path::Path) -> IssueRead {
    let Some(tracker) = crate::infra::trackers::open(repo) else {
        return (Err("0 tracker".to_string()), Vec::new());
    };

    let chains: Vec<String> = crate::ui::thread_card::load()
        .iter()
        .map(|card| card.chain().to_string())
        .collect();

    (tracker.list(), crate::domain::issues::with_thread(repo, &chains))
}

#[cfg(test)]
#[path = "start_screen_issue_tests.rs"]
mod tests;
