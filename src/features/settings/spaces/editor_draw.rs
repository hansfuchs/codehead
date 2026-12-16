//! A space's rows on the screen: the label left, the focused row on the focus bg, the last row what
//! came of the last change.

use std::fmt::Write as _;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::editor::{Editor, Row};
use super::lines::{SubLine, color, fit};
use crate::domain::spaces::COLORS;
use crate::ui::{space_filter, theme};

/// The label column: the longest label, `subscriptions`.
const LABEL: u16 = 13;
/// The values start here: the label, then 2 blanks.
pub(super) const VALUE: u16 = LABEL + 2;

/// 1 line of the rows: its row (the label on its 1st line), its value, its stop (None: a header),
/// a 2nd stop from a column of the value on (2 buttons on 1 line).
struct Shown {
    row: Row,
    label: bool,
    value: Vec<Span<'static>>,
    stop: Option<usize>,
    split: Option<(u16, usize)>,
}

impl Editor {
    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        self.hits.clear();

        let shown = self.shown(usize::from(area.width.saturating_sub(VALUE)), active);
        let room = usize::from(area.height.saturating_sub(2));

        // shortcut: 0 scroll, upgrade when a space holds more rows than 24
        for (y, line) in shown.into_iter().take(room).enumerate() {
            let row = Rect {
                y: area.y + y as u16,
                height: 1,
                ..area
            };

            self.draw_line(frame, row, line, active);
        }

        let style = if self.note.error {
            theme::fg(theme::pal().error())
        } else {
            theme::muted()
        };

        let last = Rect {
            y: area.bottom().saturating_sub(1),
            height: 1,
            ..area
        };

        frame.render_widget(Paragraph::new(Span::styled(self.note.text.clone(), style)), last);
    }

    fn draw_line(&mut self, frame: &mut Frame, row: Rect, line: Shown, active: bool) {
        let focused = active && line.stop == Some(self.focus);
        let in_row = active && self.stop().row == line.row;
        let label = if line.label { label(line.row) } else { "" };
        let mut value = Rect {
            x: row.x + VALUE,
            width: row.width.saturating_sub(VALUE),
            ..row
        };

        if line.split.is_some() {
            value = theme::outdent(value);
        }

        let head = Line::from(Span::styled(
            format!("{label:<width$}", width = usize::from(VALUE)),
            if in_row { theme::accent_bold() } else { theme::muted() },
        ));

        // the focused line: 1 bg over the whole row (a line of 2 buttons: the focused one's pill)
        if focused && line.split.is_none() {
            theme::focus_row(frame.buffer_mut(), theme::outdent(row));
        }

        frame.render_widget(Paragraph::new(head), row);

        match (self.input.as_mut(), focused) {
            (Some(input), true) => input.render(frame, value, true),
            _ => frame.render_widget(Paragraph::new(Line::from(line.value)), value),
        }

        let Some(stop) = line.stop else {
            return;
        };

        match line.split {
            Some((column, second)) => {
                let left = Rect {
                    width: value.x + column - row.x,
                    ..row
                };
                let right = Rect {
                    x: value.x + column,
                    width: value.width.saturating_sub(column),
                    ..row
                };

                self.hits.extend([(left, stop), (right, second)]);
            }
            None => self.hits.push((row, stop)),
        }
    }

    /// Every line of the rows in WIDTH columns of value.
    fn shown(&self, width: usize, active: bool) -> Vec<Shown> {
        let mut lines = Vec::new();
        let mut base = 0;

        for &row in self.rows {
            lines.extend(self.row_lines(row, base, width, active));
            base += self.items(row);
        }

        lines
    }

    /// The lines of ROW, its stops from BASE on: the label on the 1st.
    fn row_lines(&self, row: Row, base: usize, width: usize, active: bool) -> Vec<Shown> {
        let mut lines = match row {
            Row::Folders => self.folder_lines(base),
            Row::Subscriptions => self.subscription_lines(base, active),
            Row::Cancel => Vec::new(),
            Row::Save => vec![self.buttons(base, active)],
            _ => vec![Shown {
                row,
                label: true,
                value: self.value(row, width, active),
                stop: Some(base),
                split: None,
            }],
        };

        if let Some(first) = lines.first_mut() {
            first.label = true;
        }

        lines
    }

    fn folder_lines(&self, base: usize) -> Vec<Shown> {
        let roots = self
            .space
            .roots
            .iter()
            .map(|root| vec![Span::styled(root.clone(), theme::text())]);
        let add = std::iter::once(vec![Span::styled("+ add folder", theme::accent())]);

        roots
            .chain(add)
            .enumerate()
            .map(|(item, value)| Shown {
                row: Row::Folders,
                label: false,
                value,
                stop: Some(base + item),
                split: None,
            })
            .collect()
    }

    fn subscription_lines(&self, base: usize, active: bool) -> Vec<Shown> {
        let line = |value, stop, split| Shown {
            row: Row::Subscriptions,
            label: false,
            value,
            stop,
            split,
        };
        let widths = widths(&self.subs);
        let header = ["key", "login", "plan", "state", "5h", "7d"];
        let mut lines = Vec::new();

        if !self.subs.is_empty() {
            lines.push(line(
                vec![Span::styled(columns(&header, &widths), theme::muted())],
                None,
                None,
            ));
        }

        lines.extend(
            self.subs
                .iter()
                .enumerate()
                .map(|(item, sub)| line(sub_spans(sub, &widths), Some(base + item), None)),
        );

        let held = base + self.space.subscriptions.len();

        lines.extend(self.free.iter().enumerate().map(|(item, key)| {
            let value = vec![
                Span::styled(format!("+ {key}"), theme::accent()),
                Span::styled("  in 0 space · enter: add", theme::muted()),
            ];

            line(value, Some(held + item), None)
        }));

        let adds = held + self.free.len();
        let style = |stop: usize| add_button(active && self.focus == stop);
        let value = vec![
            Span::styled(" + Claude Code ", style(adds)),
            Span::raw("  "),
            Span::styled(" + Codex ", style(adds + 1)),
        ];

        lines.push(line(value, Some(adds), Some((16, adds + 1))));

        lines
    }

    fn buttons(&self, base: usize, active: bool) -> Shown {
        let style = |stop: usize| button(active && self.focus == stop);

        Shown {
            row: Row::Save,
            label: false,
            value: vec![
                Span::styled(" save ", style(base)),
                Span::raw("  "),
                Span::styled(" cancel (esc) ", style(base + 1)),
            ],
            stop: Some(base),
            split: Some((7, base + 1)),
        }
    }

    /// The value of a 1-line ROW: muted with why when empty.
    fn value(&self, row: Row, width: usize, active: bool) -> Vec<Span<'static>> {
        let space = &self.space;

        match row {
            Row::Name => vec![Span::styled(space.name.clone(), theme::text())],
            Row::Color => color_choices(&space.color, active && self.stop().row == Row::Color),
            Row::User => or_none(&space.github.user, "default GitHub login"),
            Row::Owners => or_none(&space.github.owners.join(", "), "folders only"),
            Row::SshKey => or_none(&space.github.ssh_key, "owner check only"),
            Row::Email => or_none(&space.git.email, "git config"),
            Row::Home => or_none(&space.home, ""),
            Row::Mcp => or_none(&space.mcp.join(", "), "servers of 0 space only"),
            Row::Agents => self.agents_line(width),
            _ => vec![Span::styled(self.sandbox.clone(), theme::text())],
        }
    }

    /// The names that work here only (`+N` past WIDTH), then the count of any space:
    /// `ENOCH  REGI · +3 of any space`, `none · 3 of any space`.
    fn agents_line(&self, width: usize) -> Vec<Span<'static>> {
        let (only, any) = &self.agents;

        let about = if only.is_empty() {
            format!("none · {any} of any space")
        } else {
            format!(" · +{any} of any space")
        };

        let names = fit(only, width.saturating_sub(about.chars().count()));

        vec![Span::styled(names, theme::text()), Span::styled(about, theme::muted())]
    }
}

fn label(row: Row) -> &'static str {
    match row {
        Row::Name => "name",
        Row::Color => "color",
        Row::Folders => "folders",
        Row::User => "github user",
        Row::Owners => "github owners",
        Row::SshKey => "ssh key",
        Row::Email => "git identity",
        Row::Subscriptions => "subscriptions",
        Row::Agents => "agents",
        Row::Home => "home repo",
        Row::Mcp => "mcp servers",
        Row::Sandbox => "sandbox",
        Row::Save | Row::Cancel => "",
    }
}

fn button(focused: bool) -> Style {
    if focused {
        theme::tab(true, true)
    } else {
        theme::panel()
    }
}

/// A `+ sign in` button: accent text, the pill when FOCUSED.
fn add_button(focused: bool) -> Style {
    if focused { theme::pill() } else { theme::accent() }
}

/// TEXT, or a muted `none` with WHY (if any) when it is empty.
fn or_none(text: &str, why: &str) -> Vec<Span<'static>> {
    if text.is_empty() && why.is_empty() {
        return vec![Span::styled("none", theme::muted())];
    }

    if text.is_empty() {
        return vec![Span::styled(format!("none · {why}"), theme::muted())];
    }

    vec![Span::styled(text.to_string(), theme::text())]
}

/// Every color as a tab ` ▪ sky `, CHOSEN picked (ON: the row has the focus). 0 pad before the
/// 1st: its `▪` starts in the value column like every other value.
pub(super) fn color_choices(chosen: &str, on: bool) -> Vec<Span<'static>> {
    COLORS
        .iter()
        .flat_map(|name| space_filter::choice_spans(name, Some(color(name)), *name == chosen, on))
        .skip(1)
        .collect()
}

/// The row of SUB in WIDTHS: its state cell in the color of the state, an empty `-` muted, the
/// rest text.
fn sub_spans(sub: &SubLine, widths: &[usize; 6]) -> Vec<Span<'static>> {
    let cells = cells(sub);
    let last = cells.len() - 1;

    cells
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(i, (cell, width))| {
            let text = if i == last {
                (*cell).to_string()
            } else {
                format!("{cell:<width$}")
            };

            let style = match i {
                _ if *cell == "-" => theme::muted(),
                3 => state_style(cell),
                _ => theme::text(),
            };

            Span::styled(text, style)
        })
        .collect()
}

/// A login STATE: fine green, due yellow, broken red, the default login muted.
fn state_style(state: &str) -> Style {
    let palette = theme::pal();

    match state {
        "signed in" => theme::fg(palette.success()),
        "renew soon" => theme::fg(palette.attention()),
        "expired" | "0 login" | "0 such harness" => theme::fg(palette.error()),
        "default login" => theme::muted(),
        _ => theme::text(),
    }
}

/// The 6 cells of SUB: `-` for an empty one.
fn cells(sub: &SubLine) -> [&str; 6] {
    [
        &sub.key,
        &sub.email,
        &sub.plan,
        &sub.state,
        &sub.five_hour,
        &sub.seven_day,
    ]
    .map(|cell| if cell.is_empty() { "-" } else { cell.as_str() })
}

/// The width of each column of SUBS: its widest cell or header, 2 blanks after.
fn widths(subs: &[SubLine]) -> [usize; 6] {
    let mut widths = [3, 5, 4, 5, 2, 2];

    for sub in subs {
        for (width, cell) in widths.iter_mut().zip(cells(sub)) {
            *width = (*width).max(cell.chars().count());
        }
    }

    widths.map(|width| width + 2)
}

fn columns(cells: &[&str; 6], widths: &[usize; 6]) -> String {
    let mut line = String::new();

    for (cell, width) in cells.iter().zip(widths) {
        let _ = write!(line, "{cell:<width$}");
    }

    line.trim_end().to_string()
}
