//! The form's last rows, the section `start`: its lines (`start_lines.rs`), the ways out of the
//! focused one at its end (0 row comes or goes with the cursor), the start button with its hotkey and the short form's "more options".

use super::start_lines::{Mark, StartLine, Step, Way};
use super::{App, Field, Frame, Line, Paragraph, Rect, Span, Style, UnicodeWidthStr, theme};

use crate::ui::keys::SEND_KEY;
use crate::ui::space_filter::choice_span;
use crate::ui::thread_card::fit;

/// The columns before a line's text: ` ○ sandbox   `.
const TEXT_AT: u16 = 13;
/// The columns the text of a focused line keeps beside its ways; less when the focused way needs them.
const TEXT_LEAST: u16 = 16;

impl App {
    /// The rows of the section in a form of HEIGHT rows. The full form with 0 line: the button.
    pub(super) fn start_rows(&self, height: u16) -> u16 {
        let lines = self.start_lines();
        if lines.is_empty() {
            return 1;
        }

        let most = if self.compose.simple { height / 2 } else { height / 3 };

        (2 + lines.len() as u16).min(most.max(3))
    }

    pub(super) fn draw_task_start(&mut self, frame: &mut Frame<'_>, area: Rect) {
        self.compose.start.areas.clear();

        let lines = self.start_lines();

        if !lines.is_empty() && area.height > 1 {
            let rows = Rect {
                height: area.height - 1,
                ..area
            };

            self.draw_start_lines(frame, rows, &lines);
        }

        let button = Rect {
            y: area.bottom().saturating_sub(1),
            height: area.height.min(1),
            ..area
        };

        self.draw_start_button(frame, button, &lines);
    }

    /// What `ctrl+enter` does now.
    pub(super) fn start_word(&self, lines: &[StartLine]) -> &'static str {
        if !self.task_title().is_empty() && lines.iter().any(StartLine::blocks) {
            "next open line"
        } else {
            "start"
        }
    }

    fn draw_start_button(&mut self, frame: &mut Frame<'_>, row: Rect, lines: &[StartLine]) {
        let word = format!(" {} ", self.start_word(lines));
        let more = "↓ more options";
        let start_w = format!(" {SEND_KEY}{word}").width() as u16;

        let mut spans = vec![
            Span::styled(format!(" {SEND_KEY}"), theme::accent_bold()),
            Span::styled(word, theme::bold()),
        ];

        if self.compose.simple {
            spans.extend([Span::styled("  ", theme::muted()), Span::styled(more, theme::muted())]);
        }

        frame.render_widget(Paragraph::new(Line::from(spans)), row);

        self.preview.regions.start_button = Rect {
            width: start_w.min(row.width),
            ..row
        };

        self.preview.regions.more_button = if self.compose.simple {
            Rect {
                x: row.x + start_w + 2,
                width: (more.width() as u16).min(row.width.saturating_sub(start_w + 2)),
                ..row
            }
        } else {
            Rect::default()
        };
    }

    /// The label and the LINES in AREA; too many of them scroll with the cursor.
    fn draw_start_lines(&mut self, frame: &mut Frame<'_>, area: Rect, lines: &[StartLine]) {
        let on = self.compose.field == Field::Start;
        let state = self.start_state(lines);
        let label = Rect { height: 1, ..area };
        let at = self.compose.start.at(lines);

        frame.render_widget(super::compose_draw::field_label("start", on), label);
        frame.render_widget(Line::styled(format!("{state} "), theme::muted()).right_aligned(), label);

        let room = usize::from(area.height.saturating_sub(1)).max(1);
        let first = (at + 1).saturating_sub(room);
        let rows = area.rows().skip(1);

        for (row, (i, line)) in rows.zip(lines.iter().enumerate().skip(first)) {
            self.draw_start_line(frame, row, line, on && i == at);
        }
    }

    /// LINE in ROW; its ways after its text while it has the keys (ON).
    fn draw_start_line(&mut self, frame: &mut Frame<'_>, row: Rect, line: &StartLine, on: bool) {
        let (mark, color) = match line.mark {
            Mark::Open => ("○", theme::accent()),
            Mark::Done => ("✓", theme::fg(theme::pal().green)),
            Mark::Note => ("!", theme::fg(theme::pal().yellow)),
            Mark::Failed => ("✕", theme::fg(theme::pal().red)),
        };

        let head = vec![
            Span::styled(format!(" {mark} "), color),
            Span::styled(
                format!("{:<10}", line.step.label()),
                if on { theme::accent_bold() } else { theme::muted() },
            ),
        ];

        frame.render_widget(Line::from(head), row);
        self.compose.start.areas.push((row, line.step, None));

        let mut x = TEXT_AT;

        if self.space_pills(line) {
            x = self.draw_space_pills(frame, row, on) + 2;
        }

        let room = row.width.saturating_sub(x);
        let has_ways = on && !line.ways.is_empty() && !self.space_pills(line);

        let (all, focused) = if has_ways {
            (ways_width(line), way_width(self.focused_way(line)) + 1)
        } else {
            (0, 0)
        };

        let least = TEXT_LEAST.min(room.saturating_sub(focused));

        let text = Rect {
            x: (row.x + x).min(row.right()),
            width: room.saturating_sub(all).max(least),
            ..row
        };

        let style = if line.mark == Mark::Done {
            theme::muted()
        } else {
            Style::default().fg(theme::pal().text)
        };

        let words = fit(&line.text, usize::from(text.width));
        let ways_x = x + words.width() as u16 + 2;

        frame.render_widget(Line::styled(words, style), text);

        if has_ways {
            self.draw_line_ways(frame, row, ways_x, line);
        }
    }

    fn focused_way<'line>(&self, line: &'line StartLine) -> &'line Way {
        &line.ways[self.compose.start.way.min(line.ways.len() - 1)]
    }

    /// The ways of LINE in ROW from column X on; 0 room for all: the ones before the cursor go.
    fn draw_line_ways(&mut self, frame: &mut Frame<'_>, row: Rect, x: u16, line: &StartLine) {
        let way = self.compose.start.way.min(line.ways.len() - 1);
        let widths: Vec<u16> = line.ways.iter().map(way_width).collect();
        let room = row.width.saturating_sub(x);
        let first = (0..way)
            .find(|&i| widths[i..=way].iter().sum::<u16>() <= room + 1)
            .unwrap_or(way);

        let pills = line.ways.iter().enumerate().skip(first);

        self.draw_pills(
            frame,
            row,
            x,
            line.step,
            pills.map(|(i, listed)| (i, listed.label(), i == way, i == way)),
        );
    }

    /// The spaces and `+ new space` in ROW (ON: the line has the keys). The columns they take.
    fn draw_space_pills(&mut self, frame: &mut Frame<'_>, row: Rect, on: bool) -> u16 {
        let space = &self.task_space;

        let pills: Vec<(usize, String, bool, bool)> = space
            .spaces
            .iter()
            .enumerate()
            .map(|(i, listed)| {
                let cursor = on && space.cursor == i;

                (
                    i,
                    listed.name.clone(),
                    cursor || space.picked.as_ref() == Some(&listed.id),
                    cursor,
                )
            })
            .chain([(
                space.spaces.len(),
                "+ new space".to_string(),
                on && space.cursor == space.spaces.len(),
                on && space.cursor == space.spaces.len(),
            )])
            .collect();

        self.draw_pills(frame, row, TEXT_AT, Step::Space, pills)
    }

    /// PILLS (index, label, picked, focused) in ROW from column X on, each a click area of STEP.
    /// The column after the last.
    fn draw_pills(
        &mut self,
        frame: &mut Frame<'_>,
        row: Rect,
        mut x: u16,
        step: Step,
        pills: impl IntoIterator<Item = (usize, String, bool, bool)>,
    ) -> u16 {
        for (i, label, picked, focused) in pills {
            let pill = choice_span(&label, picked, focused);
            let area = Rect {
                x: (row.x + x).min(row.right()),
                width: (pill.width() as u16).min(row.width.saturating_sub(x)),
                ..row
            };

            x += pill.width() as u16 + 1;
            frame.render_widget(Line::from(pill), area);
            self.compose.start.areas.push((area, step, Some(i)));
        }

        x
    }

    /// The 1st picked agent whose harness keeps 0 state under home: it is not signed in.
    pub(super) fn login_warning(&self) -> Option<String> {
        self.task_agents()
            .into_iter()
            .filter_map(|agent| crate::engine::harnesses::get(&agent.harness))
            .find(|harness| crate::engine::harnesses::logged_out(harness, &self.home))
            .map(|harness| {
                format!(
                    "{}: 0 login on this machine · run `{}` in a shell first",
                    harness.label, harness.bin
                )
            })
    }
}

/// The columns of WAY's pill and the gap after it.
fn way_width(way: &Way) -> u16 {
    way.label().width() as u16 + 3
}

/// The columns of LINE's ways and the gap before them.
fn ways_width(line: &StartLine) -> u16 {
    1 + line.ways.iter().map(way_width).sum::<u16>()
}
