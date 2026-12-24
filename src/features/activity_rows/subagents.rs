//! The subagents row of the thread view: the running subagents; a click opens a box with what each does now.

use std::collections::HashMap;
use std::path::PathBuf;

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseEvent};
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use super::popup::{Hit, Popup};
use crate::domain::chat::Sub;
use crate::ui::theme;

/// What a key / click asks the view to do.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Act {
    None,
    /// Stop subagent ID (the host's `sub_stop`).
    Stop(String),
}

#[derive(Default)]
struct TranscriptReads {
    /// What each running subagent does now (id → its last step), read in the background.
    now: HashMap<String, String>,
    read: Option<std::sync::mpsc::Receiver<HashMap<String, String>>>,
    /// The transcript dirs of the running subagents, watched while they run (canonical dir, its guard).
    watched: Vec<(PathBuf, crate::infra::watch::Shown)>,
    topics: Option<crate::infra::bus::Topics>,
    /// A transcript changed (or a new subagent runs): 1 read.
    due: bool,
}

#[derive(Default)]
pub(crate) struct Subagents {
    popup: Popup,
    /// The selected subagent (its id).
    selected: Option<String>,
    scroll: usize,
    reader: TranscriptReads,
    /// Box rows of the last draw: (row in the box text, subagent id).
    rows: Vec<(usize, String)>,
    /// The subagent of a 1st d: a 2nd d on it stops it.
    armed: Option<String>,
}

/// The running ones of SUBS in box order, as (subagent, depth): by master (first start first), depth first.
pub(crate) fn order(subs: &[Sub]) -> Vec<(&Sub, usize)> {
    let running: Vec<&Sub> = subs.iter().filter(|sub| sub.running()).collect();
    let mut masters: Vec<&str> = Vec::new();

    for subagent in &running {
        if !masters.contains(&subagent.master.as_str()) {
            masters.push(&subagent.master);
        }
    }

    let mut out = Vec::new();

    for master_name in masters {
        append_subtree(&running, None, master_name, 0, &mut out);

        // a subagent whose parent ended (or is unknown): at the top level of its master
        append_orphans(&running, &mut out, master_name);
    }

    out
}

fn append_orphans<'subs>(running: &[&'subs Sub], out: &mut Vec<(&'subs Sub, usize)>, master_name: &str) {
    for subagent in running.iter().filter(|candidate| {
        candidate.master == master_name
            && candidate
                .parent
                .as_deref()
                .is_some_and(|parent_id| !running.iter().any(|other| other.id == parent_id))
    }) {
        if !out.iter().any(|(placed, _)| placed.id == subagent.id) {
            out.push((subagent, 0));
            append_subtree(running, Some(&subagent.id), master_name, 1, out);
        }
    }
}

impl Subagents {
    /// Running subagents shown: their row animates.
    pub(crate) fn active(subs: &[Sub]) -> bool {
        subs.iter().any(Sub::running)
    }

    /// What the running subagents of SUBS do now: read when a transcript changed, 1 read at a time. True: news.
    pub(crate) fn tick(&mut self, subs: &[Sub]) -> bool {
        tick_subagents(self, subs)
    }

    #[cfg(test)]
    pub(crate) fn set_now(&mut self, id: &str, text: &str) {
        self.reader.now.insert(id.into(), text.into());
    }

    /// The selected subagent: the chosen one while it runs, else the 1st.
    fn current<'a>(&self, list: &[(&'a Sub, usize)]) -> Option<&'a Sub> {
        list.iter()
            .find(|(sub, _)| Some(&sub.id) == self.selected.as_ref())
            .or(list.first())
            .map(|(sub, _)| *sub)
    }

    pub(crate) fn key(&mut self, key: KeyEvent, subs: &[Sub]) -> Option<Act> {
        key_subagents(self, key, subs)
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> bool {
        match self.popup.mouse(event) {
            Hit::Miss => return false,
            Hit::Row | Hit::Inside => {}
            Hit::Scroll(rows) => self.scroll = self.scroll.saturating_add_signed(rows),
            Hit::Click => select_clicked_subagent(event, self),
        }

        true
    }

    /// The box text at WIDTH: per master a heading and its subagents, a blank row between masters. Fills `rows`.
    fn lines(&mut self, subs: &[Sub], width: usize) -> Vec<Line<'static>> {
        lines_subagents(self, subs, width)
    }

    /// Rows for the subagents area: 0 (0 running), 1 (the row), or the row + the open box (at most MAX in all).
    pub(crate) fn rows(&mut self, subs: &[Sub], width: u16, max: u16) -> u16 {
        if !Self::active(subs) {
            return 0;
        }

        if !self.popup.open {
            return 1;
        }

        (1 + 2 + self.lines(subs, width.saturating_sub(4).max(1) as usize).len() as u16).min(max.max(1))
    }

    /// AREA (`rows`): the open box on top, the subagents row at the bottom.
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, tick: usize, subs: &[Sub]) {
        self.popup.clear();

        if !Self::active(subs) || area.is_empty() {
            return;
        }

        let list = order(subs);
        let what = list
            .iter()
            .filter(|(_, depth)| *depth == 0)
            .map(|(sub, _)| format!("{}: {}", sub.master, sub.description))
            .collect::<Vec<_>>()
            .join(" · ");
        let text = format!("subagents ({}) · {what}", list.len());
        let Some(popup_area) = self.popup.draw_row(frame, area, tick, &text) else {
            return;
        };

        let hint = if self.armed.is_some() {
            " d again: stop the subagent · another key: no "
        } else {
            " ↑↓: select · d d: stop · esc: close "
        };

        let inner = super::popup::draw_frame(frame, popup_area, " subagents ", hint);
        let lines = self.lines(subs, inner.width.max(1) as usize);

        super::popup::draw_lines(frame, inner, lines, &mut self.scroll, theme::text());
    }
}

fn append_agent_type_tag(subagent: &Sub, tags: &mut Vec<String>) {
    if !subagent.agent_type.is_empty() {
        tags.push(subagent.agent_type.clone());
    }
}

#[cfg(test)]
#[path = "activity_rows_subagents_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "activity_rows_subagents_key_tests.rs"]
mod key_tests;

fn select_clicked_subagent(event: MouseEvent, subagents: &mut Subagents) {
    let row = usize::from(event.row.saturating_sub(subagents.popup.area.y + 1)) + subagents.scroll;

    if let Some((_, id)) = subagents.rows.iter().rev().find(|(start, _)| *start <= row) {
        subagents.selected = Some(id.clone());

        // the 1st `d` was for the row selected before
        subagents.armed = None;
    }
}

fn tick_subagents(subagents: &mut Subagents, subs: &[Sub]) -> bool {
    let TranscriptFiles {
        files,
        directories: dirs,
    } = watch_transcripts(&mut subagents.reader, subs);
    let topics = subagents.reader.topics.get_or_insert_with(crate::infra::bus::subscribe);

    for topic in topics.try_iter() {
        if let crate::infra::bus::Topic::Work(path) | crate::infra::bus::Topic::Rescan(path) = topic {
            subagents.reader.due |= dirs.iter().any(|dir| dir.starts_with(&path));
        }
    }

    if !files.is_empty() && subagents.reader.due && subagents.reader.read.is_none() && !cfg!(test) {
        subagents.reader.due = false;

        subagents.reader.read = Some(crate::infra::bus::job(move || {
            files
                .into_iter()
                .filter_map(|(id, transcript)| Some((id, crate::engine::subagents::activity_of(&transcript)?)))
                .collect()
        }));
    }

    let mut changed = false;

    if let Some(now) = crate::infra::bus::taken(&mut subagents.reader.read) {
        changed = now != subagents.reader.now;
        subagents.reader.now = now;
    }

    if !Subagents::active(subs) && subagents.popup.open {
        subagents.popup.open = false;
        changed = true;
    }

    changed
}

fn watch_transcripts(reader: &mut TranscriptReads, subs: &[Sub]) -> TranscriptFiles {
    let files: Vec<(String, PathBuf)> = subs
        .iter()
        .filter(|subagent| subagent.running() && !subagent.transcript.is_empty())
        .map(|sub| (sub.id.clone(), PathBuf::from(&sub.transcript)))
        .collect();
    let dirs: Vec<PathBuf> = files
        .iter()
        .filter_map(|(_, transcript)| transcript.parent().map(crate::infra::watch::canon))
        .collect();
    let before = reader.watched.len();

    reader.watched.retain(|(dir, _)| dirs.contains(dir));

    for dir in &dirs {
        if !reader.watched.iter().any(|(watched, _)| watched == dir) {
            reader.watched.push((dir.clone(), crate::infra::watch::show(dir)));
            reader.due = true;
        }
    }

    reader.due |= reader.watched.len() != before;

    TranscriptFiles {
        files,
        directories: dirs,
    }
}

fn reveal_selected(subagents: &mut Subagents) {
    let found = subagents
        .rows
        .iter()
        .find(|(_, id)| subagents.selected.as_ref() == Some(id));

    if let Some(&(row, _)) = found {
        // with the master's heading above it and its activity below
        super::popup::reveal(
            &mut subagents.scroll,
            subagents.popup.area,
            row.saturating_sub(1),
            row + 2,
        );
    }
}

fn key_subagents(subagents: &mut Subagents, key: KeyEvent, subs: &[Sub]) -> Option<Act> {
    if !subagents.popup.open {
        return None;
    }

    let list = order(subs);
    let at = subagents
        .current(&list)
        .and_then(|current| list.iter().position(|(sub, _)| sub.id == current.id))
        .unwrap_or(0);
    let current = subagents.current(&list).map(|sub| sub.id.clone());
    let armed = subagents.armed.take();

    match key.code {
        KeyCode::Esc => subagents.popup.open = false,
        KeyCode::Up => {
            subagents.selected = list.get(at.saturating_sub(1)).map(|(sub, _)| sub.id.clone());
            reveal_selected(subagents);
        }
        KeyCode::Down => {
            subagents.selected = list
                .get((at + 1).min(list.len().saturating_sub(1)))
                .map(|(sub, _)| sub.id.clone());
            reveal_selected(subagents);
        }
        KeyCode::PageDown => subagents.scroll += 5,
        KeyCode::PageUp => subagents.scroll = subagents.scroll.saturating_sub(5),
        // d d: stop the selected subagent
        KeyCode::Char('d') if key.modifiers.is_empty() && armed.is_some() && armed == current => {
            return current.map(Act::Stop);
        }
        KeyCode::Char('d') if key.modifiers.is_empty() => subagents.armed = current,
        // another key: the box closes, the key goes on (0 swallowed key)
        _ => {
            subagents.popup.open = false;
            return None;
        }
    }

    Some(Act::None)
}

fn lines_subagents(subagents: &mut Subagents, subs: &[Sub], width: usize) -> Vec<Line<'static>> {
    let list = order(subs);
    let selected = subagents
        .current(&list)
        .map(|current_subagent| current_subagent.id.clone());
    let mut out: Vec<Line<'static>> = Vec::new();

    subagents.rows.clear();
    let mut master_name: Option<&str> = None;

    for (subagent, depth) in &list {
        if master_name != Some(subagent.master.as_str()) {
            append_group_gap(&mut out, master_name);

            master_name = Some(&subagent.master);
            let group_count = list.iter().filter(|(sub, _)| sub.master == subagent.master).count();

            out.push(Line::from(vec![
                Span::styled(subagent.master.clone(), theme::bold()),
                Span::styled(
                    format!(" · {group_count} subagent{}", if group_count == 1 { "" } else { "s" }),
                    theme::muted(),
                ),
            ]));
        }

        let selected_row = selected.as_deref() == Some(subagent.id.as_str());
        let indentation = "  ".repeat(*depth);
        let mark = if selected_row { "› " } else { "  " };
        let mut description = format!("{mark}{indentation}{}", subagent.description);
        let mut tags: Vec<String> = Vec::new();

        append_agent_type_tag(subagent, &mut tags);

        if subagent.background {
            tags.push("background".into());
        }

        tags.push(super::took(subagent.start));
        let tail = format!(" · {}", tags.join(" · "));

        description = super::popup::truncate(description, width.saturating_sub(tail.chars().count()));
        subagents.rows.push((out.len(), subagent.id.clone()));

        let style = if selected_row {
            theme::accent_bold()
        } else {
            theme::text()
        };

        out.push(Line::from(vec![
            Span::styled(description, style),
            Span::styled(tail, theme::muted()),
        ]));

        let activity = activity_text(&subagents.reader, subagent);

        out.push(Line::styled(
            super::popup::truncate(format!("  {indentation}  ↳ {activity}"), width),
            theme::muted().add_modifier(Modifier::ITALIC),
        ));
    }

    out
}

fn append_group_gap(out: &mut Vec<Line<'static>>, master: Option<&str>) {
    if master.is_some() {
        out.push(Line::raw(""));
    }
}

fn append_subtree<'a>(
    running: &[&'a Sub],
    parent: Option<&str>,
    master: &str,
    depth: usize,
    out: &mut Vec<(&'a Sub, usize)>,
) {
    for subagent in running
        .iter()
        .filter(|sub| sub.master == master && sub.parent.as_deref() == parent)
    {
        out.push((subagent, depth));
        append_subtree(running, Some(&subagent.id), master, depth + 1, out);
    }
}

fn activity_text(reader: &TranscriptReads, sub: &Sub) -> String {
    reader.now.get(&sub.id).cloned().unwrap_or_else(|| {
        if sub.transcript.is_empty() {
            "running (0 steps reported by this harness)".into()
        } else {
            "starting…".into()
        }
    })
}

struct TranscriptFiles {
    files: Vec<(String, PathBuf)>,
    directories: Vec<PathBuf>,
}
