//! The checks box right of the prompt: the checks that failed in the thread, red until a later
//! run of the same command passes (then green). As high as the prompt box; a click on its
//! frame or its `more` row opens it upwards (all checks, each with its result, wrapped), as the
//! tokens box. A click on a check: the chat on the check's run, open.

use super::{Frame, KeyCode, KeyEvent, Line, Paragraph, Position, Rect, Span, View, chat, theme};
use ratatui::widgets::Clear;
use unicode_width::UnicodeWidthStr;

/// Columns of the box, the gap to the prompt incl.
const WIDTH: u16 = 42;
/// Below this width: 0 box (the prompt takes the row).
const MIN_SCREEN: u16 = 100;

#[derive(Default)]
pub(super) struct ChecksPane {
    /// The rows of the last draw: (rows of a check, index in `Thread::checks`).
    rows: Vec<(Rect, usize)>,
    /// The box as drawn: a click on it (not on a check) opens / closes it.
    rect: Rect,
    /// Open: every check, its result on a row of its own.
    pub(super) expanded: bool,
}

impl ChecksPane {
    /// Columns the box takes right of the prompt in AREA: 0 with 0 checks or a thin screen.
    pub(super) fn width(checks: &[chat::Check], area: Rect) -> u16 {
        if checks.is_empty() || area.width < MIN_SCREEN {
            0
        } else {
            WIDTH
        }
    }

    /// CHECKS as a box in AREA (next to the prompt box, as high), the failed ones first; more
    /// than its rows: the last row counts the rest. Open: the box grows up to TOP.
    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect, checks: &[chat::Check], top: u16) {
        self.rows.clear();
        self.rect = Rect::default();

        if area.width < 8 || area.height < 3 || checks.is_empty() {
            self.expanded = false;
            return;
        }

        let order = failed_first(checks);
        let room = area.bottom().saturating_sub(top);
        let width = area.width.saturating_sub(2);
        let lines: Vec<Vec<Line<'static>>> = order
            .iter()
            .map(|&i| check_lines(&checks[i], width, self.expanded))
            .collect();
        let total: usize = lines.iter().map(Vec::len).sum();

        let height = if self.expanded {
            (total as u16 + 2).clamp(area.height, room.max(area.height))
        } else {
            area.height
        };

        let outer = Rect {
            y: area.bottom() - height,
            height,
            ..area
        };
        let inner = Rect {
            x: outer.x + 1,
            y: outer.y + 1,
            width: outer.width.saturating_sub(2),
            height: outer.height.saturating_sub(2),
        };

        frame.render_widget(Clear, outer);
        draw_frame(frame, outer, checks, self.expanded);
        self.rect = outer;

        let shown = shown_count(&lines, usize::from(inner.height));
        let mut y = inner.y;

        for (check_lines, &i) in lines.into_iter().zip(&order).take(shown) {
            let rows = Rect {
                y,
                height: check_lines.len() as u16,
                ..inner
            };

            frame.render_widget(Paragraph::new(check_lines), rows);
            self.rows.push((rows, i));
            y += rows.height;
        }

        if shown < order.len() {
            let rest: Vec<&chat::Check> = order[shown..].iter().map(|&i| &checks[i]).collect();
            let row = Rect {
                y: inner.bottom() - 1,
                height: 1,
                ..inner
            };

            frame.render_widget(Paragraph::new(rest_line(&rest, inner.width)), row);
        }
    }

    /// The check (index in `Thread::checks`) of the row at AT.
    pub(super) fn at(&self, at: Position) -> Option<usize> {
        self.rows.iter().find(|(row, _)| row.contains(at)).map(|(_, i)| *i)
    }
}

/// The box as a section: its title row ` checks … 2 ✗ 1 ✓` (red while a check fails, else
/// green), the fold mark on its bottom row, the section bg under all.
fn draw_frame(frame: &mut Frame, outer: Rect, checks: &[chat::Check], expanded: bool) {
    let pal = theme::pal();
    let failed = checks.iter().filter(|check| check.failed).count();
    let fixed = checks.len() - failed;
    let color = if failed > 0 { pal.error() } else { pal.success() };
    let mut counts = Vec::new();

    if failed > 0 {
        counts.push(Span::styled(format!("{failed} ✗ "), theme::fg(pal.error())));
    }

    if fixed > 0 {
        counts.push(Span::styled(format!("{fixed} ✓ "), theme::fg(pal.success())));
    }

    let title = Rect { height: 1, ..outer };
    let bottom = Rect {
        y: outer.bottom().saturating_sub(1),
        height: 1,
        ..outer
    };
    let fold = if expanded { " ▾ esc " } else { " ▴ " };

    frame.render_widget(
        Paragraph::new(Span::styled(" checks", theme::fg(color))).style(theme::panel()),
        title,
    );
    frame.render_widget(Paragraph::new(Line::from(counts).right_aligned()), title);
    frame.render_widget(
        Paragraph::new(Line::styled(fold, theme::muted()).right_aligned()),
        bottom,
    );
    theme::fill(frame.buffer_mut(), outer, theme::section());
}

fn failed_first(checks: &[chat::Check]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..checks.len()).collect();

    order.sort_by_key(|&i| !checks[i].failed);
    order
}

/// How many checks of LINES (rows per check) fit in HEIGHT rows: all, else as many as leave 1
/// row for the rest line.
fn shown_count(lines: &[Vec<Line<'static>>], height: usize) -> usize {
    let fits = |room: usize| {
        lines
            .iter()
            .scan(0, |used, rows| {
                *used += rows.len();
                Some(*used)
            })
            .take_while(|used| *used <= room)
            .count()
    };

    if fits(height) == lines.len() {
        lines.len()
    } else {
        fits(height.saturating_sub(1))
    }
}

/// A check: its mark + command, its result right of it (OPEN: on the next rows, wrapped, max. 4).
fn check_lines(check: &chat::Check, width: u16, open: bool) -> Vec<Line<'static>> {
    let pal = theme::pal();

    let (mark, color) = if check.failed {
        (" ✗ ", pal.error())
    } else {
        (" ✓ ", pal.success())
    };

    let room = usize::from(width).saturating_sub(4);

    if open {
        let head = Line::from(vec![
            Span::styled(mark, theme::fg(color)),
            Span::styled(crate::ui::thread_card::fit(&check.command, room), theme::bold()),
        ]);
        let detail = crate::ui::text_wrap::rows_max(&check.detail, room, 4)
            .into_iter()
            .map(|row| Line::from(Span::styled(format!("   {row}"), theme::muted())));

        return std::iter::once(head).chain(detail).collect();
    }

    let detail = crate::ui::thread_card::fit(&check.detail, room * 2 / 3);
    let command = crate::ui::thread_card::fit(&check.command, room.saturating_sub(detail.width() + 2));
    let gap = room.saturating_sub(command.width() + detail.width());

    vec![Line::from(vec![
        Span::styled(mark, theme::fg(color)),
        Span::styled(command, theme::text()),
        Span::raw(" ".repeat(gap)),
        Span::styled(detail, theme::muted()),
    ])]
}

/// `+ 2 ✗ · 1 ✓ ··· more`: the checks below the box's rows.
fn rest_line(rest: &[&chat::Check], width: u16) -> Line<'static> {
    let failed = rest.iter().filter(|check| check.failed).count();
    let fixed = rest.len() - failed;
    let mut parts = Vec::new();

    if failed > 0 {
        parts.push(format!("{failed} ✗"));
    }

    if fixed > 0 {
        parts.push(format!("{fixed} ✓"));
    }

    let left = format!(" + {}", parts.join(" · "));
    let gap = usize::from(width).saturating_sub(left.width() + 5);

    Line::from(vec![
        Span::styled(left, theme::muted()),
        Span::raw(" ".repeat(gap)),
        Span::styled("more", theme::accent()),
    ])
}

impl View {
    /// A click on the checks box. On a check: the chat on the check's run, the run open. On the
    /// rest of the box: the box opens / closes.
    pub(super) fn mouse_checks(&mut self, at: Position, click: bool) -> bool {
        if !self.checks_pane.rect.contains(at) {
            return false;
        }

        if !click {
            return self.checks_pane.expanded;
        }

        let picked = self.checks_pane.at(at).and_then(|i| self.thread.checks.get(i));

        let Some(check) = picked else {
            self.checks_pane.expanded = !self.checks_pane.expanded;
            return true;
        };

        let (key, item) = (check.key, check.item);

        if !self.layout.wide_split {
            self.set_pane(super::Pane::Chat);
        }

        self.checks_pane.expanded = false;
        self.stream.open.insert(key);
        self.find_to = Some(item);
        self.stream.sections.next = Some(super::stream_sections::Scroll::Jump(chat::Hit::Run(key)));
        self.stream.dirty = true;

        true
    }

    /// Esc closes the open checks box.
    pub(super) fn key_checks(&mut self, key: KeyEvent) -> Option<bool> {
        if key.code != KeyCode::Esc || !self.checks_pane.expanded || self.menu.is_some() {
            return None;
        }

        self.checks_pane.expanded = false;
        Some(false)
    }
}
