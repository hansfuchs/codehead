//! Live harness watches, independent of the agent's foreground turn state.
use std::collections::HashSet;

use crate::{infra::background::Reads, ui::theme};
use ratatui::crossterm::event::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::{Line, Span},
    widgets::{Clear, Paragraph},
};

/// Rows of the method (the watch's command) in the box at most: the output gets the rest.
const METHOD_ROWS: usize = 6;

#[derive(Default)]
struct MonitorReads {
    /// None: the host did not answer in time (busy, e.g. a message to deliver): 0 change, 1 retry.
    reads: Reads<String, Option<Vec<Watch>>>,
    retry: bool,
    /// Bus topics: a file of the thread or of a kid changed → 1 read (0 timer).
    topics: Option<crate::infra::bus::Topics>,
    read_once: bool,
}

#[derive(Default)]
pub(crate) struct Monitors {
    pub watches: Vec<Watch>,
    /// The thread's id: `d` ends processes of its host only.
    thread: String,
    reader: MonitorReads,
    open: bool,
    selected: usize,
    output: super::monitor_output::OutputPane,
    bar: Rect,
    popup: Rect,
    hover: bool,
    /// Watches ended here (`d`): hidden until their transcript says so too.
    ended: HashSet<String>,
    /// Watches that ended while selected in the open box: they stay until it closes, their last output readable.
    finished: HashSet<String>,
    /// A line for the view's toast (`d`: what ended, or why not).
    note: Option<String>,
    /// A 1st d: a 2nd d ends the selected watch.
    armed: bool,
}

impl Monitors {
    pub(crate) fn new(thread: &str) -> Self {
        Self {
            watches: crate::infra::background::snapshot(&format!("monitors-{thread}")).unwrap_or_default(),
            thread: thread.to_string(),
            ..Default::default()
        }
    }
    pub(crate) fn tick(&mut self, thread: &str, kids: &[String]) -> bool {
        tick_monitors(self, thread, kids)
    }
    pub(crate) fn key(&mut self, key: KeyEvent) -> bool {
        key_monitors(self, key)
    }

    /// The last `d` result, once.
    pub(crate) fn take_note(&mut self) -> Option<String> {
        self.note.take()
    }

    /// Monitors shown: their row animates.
    pub(crate) fn active(&self) -> bool {
        !self.watches.is_empty()
    }

    /// The box is open: the view gives the monitors area more rows.
    pub(crate) fn open(&self) -> bool {
        self.open
    }

    /// Rows for the monitors area at WIDTH: 0 (0 watches), 1 (the row), or the row + the open box (at most MAX in all).
    pub(crate) fn rows(&self, width: u16, max: u16) -> u16 {
        if self.watches.is_empty() {
            return 0;
        }

        if !self.open {
            return 1;
        }

        let lines = self.lines(width.saturating_sub(4).max(1) as usize).len() as u16;

        (3 + lines).saturating_add(self.output.rows()).min(max.max(1))
    }

    /// The open box's text above its output: 1 row per watch, then the selected one's task and method.
    fn lines(&self, width: usize) -> Vec<Line<'static>> {
        lines_monitors(self, width)
    }

    /// The file the output pane shows: the selected watch's output, or (tab) the file it follows.
    fn source(&self) -> Option<String> {
        let watch = self.watches.get(self.selected).filter(|_| self.open)?;

        if self.output.target {
            watch.target.clone()
        } else {
            watch.output.clone()
        }
    }

    fn select(&mut self, i: usize) {
        self.selected = i.min(self.watches.len().saturating_sub(1));
        self.output.target = false;
        self.output.chosen = false;
    }

    pub(crate) fn mouse(&mut self, event: MouseEvent) -> bool {
        mouse_monitors(self, event)
    }

    /// AREA: the monitors area (`rows`): the open box on top, the monitors row at the bottom.
    pub(crate) fn render(&mut self, frame: &mut Frame, area: Rect, tick: usize) {
        render_monitors(self, frame, area, tick);
    }
}

#[cfg(test)]
#[path = "activity_rows_monitors_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "activity_rows_monitors_process_tests.rs"]
mod process_tests;

pub(crate) use crate::domain::monitors::*;

#[cfg(test)]
use serde_json::Value;

/// `d`: end the selected watch (its process), then hide it.
fn end_selected(monitors: &mut Monitors) {
    let Some(watch) = monitors.watches.get(monitors.selected).cloned() else {
        return;
    };

    let killed = kill(&monitors.thread, &watch.command);

    monitors.note = Some(match killed {
        0 => format!(
            "monitor {}: 0 process found (it ended already?) · hidden",
            watch.description
        ),
        count => format!(
            "monitor ended: {} ({count} process{})",
            watch.description,
            if count == 1 { "" } else { "es" }
        ),
    });
    monitors.ended.insert(watch.key());
    monitors.watches.retain(|other| other.key() != watch.key());
    monitors.select(monitors.selected);

    if monitors.watches.is_empty() {
        monitors.open = false;
    }
}

fn select_clicked_monitor(event: MouseEvent, monitors: &mut Monitors) {
    let row = usize::from(event.row.saturating_sub(monitors.popup.y + 1));

    if row < monitors.watches.len() {
        // the 1st `d` was for the row selected before
        monitors.armed = false;
        monitors.select(row);
    }
}

/// Takes NEXT. A selected watch that ended on its own stays, marked: its last output is what the owner reads.
fn replace_watches(monitors: &mut Monitors, mut next: Vec<Watch>) {
    let selected = monitors.watches.get(monitors.selected).map(Watch::key);
    let listed = |watches: &[Watch], key: &String| watches.iter().any(|watch| watch.key() == *key);

    if let Some(watch) = monitors.watches.get(monitors.selected)
        && monitors.open
        && !monitors.ended.contains(&watch.key())
        && !listed(&next, &watch.key())
    {
        monitors.finished.insert(watch.key());
        next.push(watch.clone());
    }

    monitors.finished.retain(|key| listed(&next, key));
    monitors.watches = next;

    monitors.selected = selected
        .and_then(|key| monitors.watches.iter().position(|watch| watch.key() == key))
        .unwrap_or(monitors.selected)
        .min(monitors.watches.len().saturating_sub(1));
}

fn monitor_style(i: usize, monitors: &Monitors) -> ratatui::prelude::Style {
    if i == monitors.selected {
        theme::accent_bold()
    } else {
        theme::text()
    }
}

fn tick_monitors(monitors: &mut Monitors, thread: &str, kids: &[String]) -> bool {
    let id = thread.to_string();

    // the 1st read, then 1 per change of the files of the thread or of a kid (KIDS)
    let topics = monitors.reader.topics.get_or_insert_with(crate::infra::bus::subscribe);
    let mut due = !std::mem::replace(&mut monitors.reader.read_once, true) | std::mem::take(&mut monitors.reader.retry);

    for topic in topics.try_iter() {
        if let crate::infra::bus::Topic::Thread(
            tid,
            crate::infra::bus::Part::Meta | crate::infra::bus::Part::Log | crate::infra::bus::Part::Other,
        ) = topic
        {
            due |= tid == id || kids.contains(&tid);
        }
    }

    // an expiry: the next draw drops it (below); a change: 1 read at once
    if due {
        monitors.reader.reads.forget(&id);
        monitors.reader.reads.request(id.clone(), move || load(&id));
    }

    let mut changed = false;
    let before = monitors.watches.len();
    let mut next = monitors.watches.clone();

    // closed: the ended ones the box kept go, before a fresh read may list one of them as running again
    if !monitors.open {
        next.retain(|watch| !monitors.finished.contains(&watch.key()));
        monitors.finished.clear();
    }

    for (_, watches) in monitors.reader.reads.poll() {
        match watches {
            Some(fresh) => {
                next = fresh;
                changed = true;
            }
            None => monitors.reader.retry = true,
        }
    }

    let now = crate::engine::now_ms();

    next.retain(|watch| {
        let key = watch.key();

        !monitors.ended.contains(&key)
            && (monitors.finished.contains(&key) || watch.expires.is_none_or(|end| end > now))
    });

    replace_watches(monitors, next);
    changed |= before != monitors.watches.len();

    if monitors.watches.is_empty() {
        monitors.open = false;
    }

    tick_output(monitors) || changed
}

/// The output pane reads the selected watch's output, or its target while it has none. True: the text changed.
fn tick_output(monitors: &mut Monitors) -> bool {
    let source = monitors.source();
    let changed = monitors.output.tick(source.as_deref());

    if !show_target(monitors) {
        return changed;
    }

    // 0 output of its own (yet): what the watch writes or follows
    monitors.output.target = true;

    let source = monitors.source();

    monitors.output.tick(source.as_deref()) || changed
}

fn key_monitors(monitors: &mut Monitors, key: KeyEvent) -> bool {
    if !monitors.open {
        return false;
    }

    let armed = std::mem::take(&mut monitors.armed);

    match key.code {
        KeyCode::Esc => monitors.open = false,
        KeyCode::Up => monitors.select(monitors.selected.saturating_sub(1)),
        KeyCode::Down => monitors.select(monitors.selected + 1),
        KeyCode::PageDown => monitors.output.scroll(-5),
        KeyCode::PageUp => monitors.output.scroll(5),
        KeyCode::End => monitors.output.follow(),
        KeyCode::Tab => toggle_target(monitors),
        // d d: end the selected watch
        KeyCode::Char('d') if key.modifiers.is_empty() && armed => end_selected(monitors),
        KeyCode::Char('d') if key.modifiers.is_empty() => monitors.armed = true,
        // another key: the box closes, the key goes on (0 swallowed key)
        _ => {
            monitors.open = false;
            return false;
        }
    }

    true
}

fn lines_monitors(monitors: &Monitors, width: usize) -> Vec<Line<'static>> {
    let Some(watch) = monitors.watches.get(monitors.selected) else {
        return Vec::new();
    };

    let mut out: Vec<Line<'static>> = monitors
        .watches
        .iter()
        .enumerate()
        .map(|(i, watch_entry)| {
            let chars: Vec<_> = format!(
                "{} {} · {} · {}",
                if i == monitors.selected { "›" } else { " " },
                watch_entry.agent,
                watch_entry.harness,
                watch_entry.description
            )
            .chars()
            .collect();
            let (_, end) = crate::ui::textarea::wrap(&chars, width)[0];

            let style = monitor_style(i, monitors);

            Line::styled(chars[..end].iter().collect::<String>(), style)
        })
        .collect();

    out.push(Line::default());
    out.push(Line::styled(task_line(monitors, watch), theme::muted()));
    out.extend(method_lines(&watch.command, width));
    out.push(Line::default());

    out
}

/// `tab`: the output pane shows the file the selected watch follows, or its own output again.
fn toggle_target(monitors: &mut Monitors) {
    let followed = monitors
        .watches
        .get(monitors.selected)
        .is_some_and(|watch| watch.target.is_some());

    monitors.output.target = followed && !monitors.output.target;
    monitors.output.chosen = true;
}

/// The selected watch shows its target: it has 0 output of its own, and the owner did not pick a file with tab.
fn show_target(monitors: &Monitors) -> bool {
    let pane = &monitors.output;
    if !monitors.open || pane.target || pane.chosen {
        return false;
    }

    monitors
        .watches
        .get(monitors.selected)
        .is_some_and(|watch| watch.target.is_some() && (watch.output.is_none() || pane.empty()))
}

fn task_line(monitors: &Monitors, watch: &Watch) -> String {
    let state = if monitors.finished.contains(&watch.key()) {
        " · ended".to_string()
    } else {
        watch.expires.map_or_default(|expires| {
            format!(
                " · expires in {}s",
                expires.saturating_sub(crate::engine::now_ms()) / 1000
            )
        })
    };

    let followed = if watch.target.is_some() {
        " · target file (tab)"
    } else {
        ""
    };

    format!(
        "task {} · {} · {}{state}{followed}",
        watch.id, watch.agent, watch.harness
    )
}

/// COMMAND as shell code, highlighted, wrapped to WIDTH: `METHOD_ROWS` rows at most.
fn method_lines(command: &str, width: usize) -> Vec<Line<'static>> {
    let source: String = command.chars().map(printable_character).collect();
    let colored = crate::ui::code::highlight(&source, "sh");

    let mut rows: Vec<Line<'static>> = colored
        .iter()
        .flat_map(|line| line.chunks(width.max(1)))
        .map(|chunk| {
            Line::from(
                chunk
                    .iter()
                    .map(|(color, character)| Span::styled(character.to_string(), *color))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();

    if rows.len() > METHOD_ROWS {
        let more = rows.len() - (METHOD_ROWS - 1);

        rows.truncate(METHOD_ROWS - 1);
        rows.push(Line::styled(format!("… +{more} rows"), theme::muted()));
    }

    rows
}

fn printable_character(character: char) -> char {
    if character.is_control() && character != '\n' {
        ' '
    } else {
        character
    }
}

fn mouse_monitors(monitors: &mut Monitors, event: MouseEvent) -> bool {
    let at = Position {
        x: event.column,
        y: event.row,
    };

    monitors.hover = monitors.bar.contains(at);

    if matches!(event.kind, MouseEventKind::Down(MouseButton::Left)) && monitors.bar.contains(at) {
        monitors.open = !monitors.open;
        return true;
    }

    if monitors.open && monitors.popup.contains(at) {
        match event.kind {
            MouseEventKind::ScrollDown => monitors.output.scroll(-1),
            MouseEventKind::ScrollUp => monitors.output.scroll(1),
            MouseEventKind::Down(MouseButton::Left) => {
                self::select_clicked_monitor(event, monitors);
            }
            _ => {}
        }

        return true;
    }

    false
}

fn render_monitors(monitors: &mut Monitors, frame: &mut Frame, area: Rect, tick: usize) {
    monitors.bar = Rect::default();
    monitors.popup = Rect::default();

    if monitors.watches.is_empty() || area.is_empty() {
        return;
    }

    let anchor = Rect {
        y: area.bottom() - 1,
        height: 1,
        ..area
    };

    monitors.bar = anchor;
    frame.render_widget(Clear, anchor);
    let descriptions = monitors
        .watches
        .iter()
        .map(|watch| format!("{}: {}", watch.agent, watch.description))
        .collect::<Vec<_>>()
        .join(" · ");
    let wave = ["◐", "◓", "◑", "◒"][tick % 4];

    let style = if monitors.hover {
        theme::accent().bg(theme::pal().surface1)
    } else {
        theme::accent()
    };

    let hint = if monitors.open {
        "click: close"
    } else {
        "click: details"
    };

    frame.render_widget(
        Paragraph::new(format!(
            "{wave} monitors ({}) · {descriptions} · {hint}",
            monitors.watches.len()
        ))
        .style(style),
        anchor,
    );

    if monitors.open && area.height >= 4 {
        render_box(monitors, frame, area);
    }
}

/// The open box in AREA above the monitors row: the watches, the selected one's method, its output.
fn render_box(monitors: &mut Monitors, frame: &mut Frame, area: Rect) {
    let popup_area = Rect {
        height: area.height - 1,
        ..area
    };

    monitors.popup = popup_area;

    let hint = if monitors.armed {
        " d again: end the watch · another key: no "
    } else {
        " ↑↓: select · pgup pgdn: scroll · end: follow · d d: end · esc: close "
    };

    let inner = super::popup::draw_frame(frame, popup_area, " monitors ", hint);
    let lines = monitors.lines(inner.width.max(1) as usize);

    // the output keeps its title + 1 row at least: a long watch list gives way
    let details = Rect {
        height: (lines.len() as u16).min(inner.height.saturating_sub(2)),
        ..inner
    };

    let output = Rect {
        y: details.bottom(),
        height: inner.height - details.height,
        ..inner
    };

    frame.render_widget(Paragraph::new(lines).style(theme::text()), details);
    monitors.output.draw(frame, output);
}
