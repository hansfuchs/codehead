//! The output pane of the monitors box: the end of the selected watch's output file, live.
use std::path::Path;
use std::time::{Duration, Instant};

use crate::domain::monitor_output::{Tail, tail};
use crate::{infra::background::Reads, ui::theme};
use ratatui::{Frame, layout::Rect, text::Line, widgets::Paragraph};

/// The end of the file read: a build log grows to MBs, the pane shows its last screens.
const TAIL_BYTES: u64 = 64 * 1024;

/// 1 read of the file per interval while the box is open (0 bus topic for a temp file).
const EVERY: Duration = Duration::from_millis(500);

#[derive(Default)]
pub(super) struct OutputPane {
    reads: Reads<String, Option<Tail>>,
    /// The file shown: the selected watch's output, or the file it follows.
    path: Option<String>,
    /// None: 0 file at the path (yet).
    shown: Option<Tail>,
    /// 1 read of the path came in: SHOWN says what the file holds.
    loaded: bool,
    lines: Vec<Line<'static>>,
    read_at: Option<Instant>,
    /// Rows scrolled up from the end. 0: the pane follows the output.
    above: usize,
    /// The file the watch follows instead of its own output.
    pub(super) target: bool,
    /// The owner picked the file (tab): the pane switches to the target on its own no more.
    pub(super) chosen: bool,
}

/// Rows of NEW below what OLD held. By size, not by row count: past `TAIL_BYTES` the count stays about the same.
fn added_rows(old: Option<&Tail>, new: Option<&Tail>) -> usize {
    let (Some(old), Some(new)) = (old, new) else {
        return 0;
    };

    let added = usize::try_from(new.size.saturating_sub(old.size)).unwrap_or(usize::MAX);
    let kept = &new.text.as_bytes()[..new.text.len().saturating_sub(added)];

    new.text.lines().count() - String::from_utf8_lossy(kept).lines().count()
}

impl OutputPane {
    /// PATH: the file to show (None: the box is closed, or the watch has none). True: the text changed.
    pub(super) fn tick(&mut self, path: Option<&str>) -> bool {
        if self.path.as_deref() != path {
            self.reads.invalidate();
            self.path = path.map(str::to_string);
            self.shown = None;
            self.loaded = false;
            self.lines.clear();
            self.read_at = None;
            self.above = 0;
        }

        let Some(path) = self.path.clone() else {
            return false;
        };

        if self.read_at.is_none_or(|at| at.elapsed() >= EVERY) {
            let file = path.clone();

            self.read_at = Some(Instant::now());
            self.reads.forget(&path);
            self.reads
                .request(path.clone(), move || tail(Path::new(&file), TAIL_BYTES));
        }

        // 1 file per pane: the last read of it in
        let fresh = self
            .reads
            .poll()
            .into_iter()
            .filter(|(file, _)| *file == path)
            .map(|(_, fresh)| fresh)
            .next_back();
        let Some(fresh) = fresh else {
            return false;
        };

        self.loaded = true;

        if fresh == self.shown {
            return false;
        }

        self.show(fresh);

        true
    }

    /// 1 read came in, of 0 file or of an empty one: 0 output (yet).
    pub(super) fn empty(&self) -> bool {
        self.loaded && self.shown.as_ref().is_none_or(|end| end.size == 0)
    }

    fn show(&mut self, fresh: Option<Tail>) {
        self.lines = fresh
            .as_ref()
            .map_or_default(|end| crate::ui::ansi::to_lines(&printable(&end.text)));

        // scrolled up: the rows on screen stay, the new ones come in below
        if self.above > 0 {
            self.above += added_rows(self.shown.as_ref(), fresh.as_ref());
        }

        self.shown = fresh;
    }

    /// Rows the pane asks for: its title + its text (1 row at least: the `0 output` line).
    pub(super) fn rows(&self) -> u16 {
        if self.path.is_none() {
            return 1;
        }

        1 + self.lines.len().clamp(1, usize::from(u16::MAX) - 1) as u16
    }

    /// ROWS up (negative: down, to the end at most).
    pub(super) fn scroll(&mut self, rows: isize) {
        self.above = self.above.saturating_add_signed(rows);
    }

    pub(super) fn follow(&mut self) {
        self.above = 0;
    }

    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        if area.is_empty() {
            return;
        }

        let title = Rect { height: 1, ..area };

        let body = Rect {
            y: area.y + 1,
            height: area.height - 1,
            ..area
        };

        let most = self.lines.len().saturating_sub(usize::from(body.height));

        self.above = self.above.min(most);
        frame.render_widget(Paragraph::new(self.title()).style(theme::accent()), title);

        if self.path.is_some() && self.shown.is_none() {
            frame.render_widget(Paragraph::new("0 output file (yet)").style(theme::muted()), body);
            return;
        }

        let rows: Vec<Line<'static>> = self
            .lines
            .iter()
            .skip(most - self.above)
            .take(usize::from(body.height))
            .cloned()
            .collect();

        frame.render_widget(Paragraph::new(rows).style(theme::text()), body);
    }

    fn title(&self) -> String {
        let Some(path) = &self.path else {
            return "output: 0 file of this watch (its harness keeps none)".into();
        };

        let source = if self.target {
            format!("target · {path}")
        } else {
            "output".into()
        };

        let size = self.shown.as_ref().map_or(0, |end| end.size);

        let state = if self.above == 0 {
            "live".to_string()
        } else {
            format!("{} rows up · end: follow", self.above)
        };

        format!("{source} · {} · {state}", kilobytes(size))
    }
}

fn kilobytes(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else {
        format!("{} kB", size / 1024)
    }
}

/// TEXT as a terminal would show it: the last state of a line redrawn with `\r`, 0 control characters but ESC.
fn printable(text: &str) -> String {
    text.lines()
        .map(|line| {
            line.trim_end_matches('\r')
                .rsplit('\r')
                .next()
                .unwrap_or_default()
                .replace('\t', "    ")
                .chars()
                .filter(|character| !character.is_control() || *character == '\u{1b}')
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
#[path = "activity_rows_monitor_output_tests.rs"]
mod tests;
