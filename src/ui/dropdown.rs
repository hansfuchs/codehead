//! The frame every dropdown shares: label, scroll window with ▲ / ▼, and a place with room at its anchor.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::Modifier;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::widgets::{Block, BorderType, Borders, Clear};
use unicode_width::UnicodeWidthStr;

use crate::ui::theme;

/// Live preview of a dropdown: ↑↓ put the row into the text, the text typed before the 1st move stays the query.
#[derive(Clone, Debug, Default)]
pub(crate) struct Preview {
    at: Option<crate::ui::textarea::Pos>,
    typed: String,
    shown: String,
}

impl Preview {
    /// TA holds the preview: its start and the text typed before it. None: 0 preview.
    pub(crate) fn typed(&self, input: &crate::ui::textarea::TextArea) -> Option<(crate::ui::textarea::Pos, String)> {
        let at = self.at?;

        (input.since(at)? == self.shown).then(|| (at, self.typed.clone()))
    }

    /// TEXT into TA from AT to the cursor (in place of TYPED, the query, or the last preview).
    pub(crate) fn show(
        &mut self,
        input: &mut crate::ui::textarea::TextArea,
        at: crate::ui::textarea::Pos,
        typed: &str,
        text: &str,
    ) {
        if self.typed(input).is_none() {
            self.typed = typed.to_string();
        }

        input.replace_to_cursor(at, text);
        self.at = Some(at);
        self.shown = text.to_string();
    }

    pub(crate) fn clear(&mut self) {
        self.at = None;
    }

    /// The typed text back in place of the preview: a filter char then types after it. True: a preview was there.
    pub(crate) fn revert(&mut self, input: &mut crate::ui::textarea::TextArea) -> bool {
        let Some((at, typed)) = self.typed(input) else {
            return false;
        };

        input.replace_to_cursor(at, &typed);
        self.at = None;
        true
    }
}

/// Most rows a dropdown shows at a time.
pub(crate) const MAX_ROWS: usize = 10;

/// First row in view, so that CURSOR (of LEN rows) is 1 of the SHOWN rows. OFFSET: the last value.
pub(crate) fn fit(offset: usize, cursor: usize, len: usize, shown: usize) -> usize {
    if shown == 0 || len <= shown {
        return 0;
    }

    let off = offset.min(len - shown);

    if cursor < off {
        cursor
    } else if cursor >= off + shown {
        cursor + 1 - shown
    } else {
        off
    }
}

/// A section's label line, or a row (its index). A label is never a row: the cursor, clicks and filters skip it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Entry<'label> {
    Section(&'label str),
    Row(usize),
}

/// The lines of rows in sections (SECTIONS: each row's label, a section's rows adjacent), a label line before each.
pub(crate) fn sectioned<'label>(sections: &[&'label str]) -> Vec<Entry<'label>> {
    let mut lines = Vec::new();

    for (row, label) in sections.iter().enumerate() {
        if row == 0 || sections[row - 1] != *label {
            lines.push(Entry::Section(label));
        }

        lines.push(Entry::Row(row));
    }

    lines
}

/// First line of LINES in view so that row CURSOR shows, with its section's label when the row opens the section.
pub(crate) fn fit_sectioned(offset: usize, cursor: usize, lines: &[Entry<'_>], shown: usize) -> usize {
    let at = lines.iter().position(|line| *line == Entry::Row(cursor)).unwrap_or(0);
    let off = fit(offset, at, lines.len(), shown);
    if off == at && at > 0 && matches!(lines[at - 1], Entry::Section(_)) {
        return at - 1;
    }

    off
}

/// The rule of section LABEL in the dropdown AREA, joined to its border. ACTIVE: accent, else gray (a parent).
pub(crate) fn section_rule(frame: &mut Frame, area: Rect, y: u16, label: &str, active: bool) {
    if area.width < 2 {
        return;
    }

    let (join, title) = if active {
        (theme::accent(), theme::accent_bold())
    } else {
        (theme::line(), theme::muted())
    };

    let buf = frame.buffer_mut();

    buf[(area.x, y)].set_symbol("├").set_style(join);

    for x in area.x + 1..area.right() - 1 {
        buf[(x, y)].set_symbol("─").set_style(theme::line());
    }

    buf[(area.right() - 1, y)].set_symbol("┤").set_style(join);

    if !label.is_empty() {
        let text = format!(" {label} ");

        frame.render_widget(
            Paragraph::new(Span::styled(text.clone(), title)),
            Rect {
                x: area.x + 2,
                y,
                width: (text.width() as u16).min(area.width.saturating_sub(3)),
                height: 1,
            },
        );
    }
}

/// A dropdown for the trigger at AT: right below its row, else a side of AVOID. (above, the room there, the anchor).
pub(crate) fn beside(bounds: Rect, avoid: Rect, at: Position, rows: u16) -> (bool, Rect, Rect) {
    let under_y = (at.y + 1).clamp(bounds.y, bounds.bottom());
    let under = Rect {
        y: under_y,
        height: bounds.bottom() - under_y,
        ..bounds
    };

    let above = Rect {
        height: avoid.y.saturating_sub(bounds.y).min(bounds.height),
        ..bounds
    };
    if under.height >= rows.max(above.height) {
        return (false, under, Rect::new(at.x, at.y, 1, 1));
    }

    let below_y = avoid.bottom().clamp(bounds.y, bounds.bottom());
    let below = Rect {
        y: below_y,
        height: bounds.bottom() - below_y,
        ..bounds
    };
    let up = above.height >= rows || above.height >= below.height;
    let anchor_y = if up { avoid.y } else { avoid.bottom().saturating_sub(1) };
    let anchor = Rect::new(at.x, anchor_y, 1, 1);

    (up, if up { above } else { below }, anchor)
}

/// Area of a dropdown at ANCHOR inside BOUNDS; ABOVE: the side tried first, else the roomier one. None: 0 room.
pub(crate) fn place(anchor: Rect, width: u16, rows: usize, bounds: Rect, above: bool) -> Option<Rect> {
    place_max(anchor, width, rows, MAX_ROWS, bounds, above)
}

/// [`place`] with max. MAX rows in view.
pub(crate) fn place_max(
    anchor: Rect,
    max_width: u16,
    rows: usize,
    max: usize,
    bounds: Rect,
    above: bool,
) -> Option<Rect> {
    let want = rows.clamp(1, max) as u16 + 2;
    let up = anchor.y.saturating_sub(bounds.y);
    let down = bounds.bottom().saturating_sub(anchor.bottom());
    let (first, second) = if above { (up, down) } else { (down, up) };
    let use_first = first >= want || first >= second;
    let room = if use_first { first } else { second };
    let height = want.min(room);
    if height < 3 {
        return None;
    }

    let y = if use_first == above {
        anchor.y - height
    } else {
        anchor.bottom()
    };

    let width = max_width.min(bounds.width);
    let x = anchor.x.min(bounds.right().saturating_sub(width)).max(bounds.x);

    Some(Rect { x, y, width, height })
}

/// Area of a submenu beside its PARENT, else above or below STACK. None: 0 room, it is never over the parent.
pub(crate) fn place_beside(
    parent: Rect,
    row_y: u16,
    width: u16,
    rows: usize,
    bounds: Rect,
    stack: Rect,
) -> Option<Rect> {
    place_beside_max(parent, row_y, width, rows, MAX_ROWS, bounds, stack)
}

/// [`place_beside`] with max. MAX rows in view (a preview that shows a whole sequence).
pub(crate) fn place_beside_max(
    parent: Rect,
    row_y: u16,
    max_width: u16,
    rows: usize,
    max: usize,
    bounds: Rect,
    stack: Rect,
) -> Option<Rect> {
    let height = (rows.clamp(1, max) as u16 + 2).min(bounds.height);
    if height < 3 {
        return None;
    }

    let width = max_width.min(bounds.width);

    let beside = beside_column(parent, stack, bounds, width);

    if let Some(x) = beside {
        let y = row_y.saturating_sub(1).min(bounds.bottom() - height).max(bounds.y);

        return Some(Rect { x, y, width, height });
    }

    let x = parent.x.min(bounds.right() - width).max(bounds.x);
    let up = stack.y.saturating_sub(bounds.y);
    let down = bounds.bottom().saturating_sub(stack.bottom());

    if up >= height || (up >= 3 && up >= down) {
        let up_height = height.min(up);

        return Some(Rect {
            x,
            y: stack.y - up_height,
            width,
            height: up_height,
        });
    }

    (down >= 3).then_some(Rect {
        x,
        y: stack.bottom(),
        width,
        height: height.min(down),
    })
}

/// Area of a submenu that takes PARENT's place (0 room beside it): its rows, as wide as the wider of the 2.
pub(crate) fn in_place_of(parent: Rect, width: u16, bounds: Rect) -> Rect {
    let width = width.max(parent.width).min(bounds.width);
    let x = parent.x.min(bounds.right().saturating_sub(width)).max(bounds.x);

    Rect { x, width, ..parent }
}

/// A dropdown's frame. UP / DOWN: rows wait above / below; ACTIVE: it has the keys. Returns the area of the rows.
pub(crate) fn frame(frame: &mut Frame, area: Rect, label: &str, note: &str, state: FrameState) -> Rect {
    let FrameState { up, down, active } = state;

    frame.render_widget(Clear, area);
    let border = if active { theme::accent() } else { theme::line() };
    let mut block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(border)
        .title(Span::styled(
            format!(" {label} "),
            if active { theme::accent_bold() } else { theme::muted() },
        ))
        .style(Style::default().bg(theme::pal().on_accent).fg(theme::pal().text));

    if !note.is_empty() {
        block = block.title_bottom(theme::frame_hints(note, area.width).right_aligned());
    }

    let inner = block.inner(area);

    frame.render_widget(block, area);

    if inner.height > 0 && area.width > 0 {
        frame_buf(frame, area, up, down, inner);
    }

    inner
}

fn frame_buf(frame: &mut Frame<'_>, area: Rect, up: bool, down: bool, inner: Rect) {
    let x = area.right() - 1;
    let style = theme::accent_bold().bg(theme::pal().on_accent);
    let buf = frame.buffer_mut();

    if up && down && inner.height == 1 {
        buf[(x, inner.y)].set_symbol("↕").set_style(style);
    } else {
        if up {
            buf[(x, inner.y)].set_symbol("▲").set_style(style);
        }

        if down {
            buf[(x, inner.bottom() - 1)].set_symbol("▼").set_style(style);
        }
    }
}

/// A row of [`list`]. NOW: the current choice (`●`), MARKS: chars of the text a filter matched.
#[derive(Clone, Default)]
pub(crate) struct Row {
    pub text: String,
    pub detail: String,
    pub now: bool,
    pub marks: Vec<usize>,
}

/// A list dropdown; a detail gets max. half a row. Returns the new offset and the drawn rows for clicks.
#[derive(Clone, Copy)]
pub(crate) struct List<'content> {
    pub label: &'content str,
    pub note: &'content str,
    pub rows: &'content [Row],
    pub cursor: usize,
    pub offset: usize,
    pub empty: &'content str,
}
pub(crate) fn list(frame: &mut Frame, area: Rect, content: List<'_>) -> (usize, Vec<(Rect, usize)>) {
    list_in(frame, area, content, true)
}

/// [`list`]; ACTIVE: the dropdown with the keys (a parent of an open submenu: false, gray).
pub(crate) fn list_in(frame: &mut Frame, area: Rect, content: List<'_>, active: bool) -> (usize, Vec<(Rect, usize)>) {
    let List {
        label,
        note,
        rows,
        cursor: cur,
        offset,
        empty,
    } = content;
    let count = rows.len();
    let shown = (area.height as usize).saturating_sub(2);
    let off = fit(offset, cur, count, shown);
    let inner = self::frame(
        frame,
        area,
        label,
        note,
        FrameState {
            up: off > 0,
            down: off + shown < count,
            active,
        },
    );

    if count == 0 {
        frame.render_widget(
            Paragraph::new(Line::styled(format!(" {empty}"), theme::muted())),
            Rect {
                height: inner.height.min(1),
                ..inner
            },
        );
    }

    let out = Vec::new();

    draw_list_rows(frame, rows, cur, shown, off, inner, out)
}

fn draw_list_rows(
    frame: &mut Frame<'_>,
    rows: &[Row],
    cur: usize,
    shown: usize,
    off: usize,
    inner: Rect,
    mut out: Vec<(Rect, usize)>,
) -> (usize, Vec<(Rect, usize)>) {
    for (j, it) in rows.iter().enumerate().skip(off).take(shown) {
        draw_list_row(frame, cur, off, inner, &mut out, j, it);
    }

    (off, out)
}

fn draw_list_row(
    frame: &mut Frame<'_>,
    cur: usize,
    off: usize,
    inner: Rect,
    out: &mut Vec<(Rect, usize)>,
    j: usize,
    it: &Row,
) {
    let row = Rect {
        y: inner.y + (j - off) as u16,
        height: 1,
        ..inner
    };
    let highlighted = j == cur;

    let style = if highlighted {
        theme::pill().add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(theme::pal().text)
    };

    let dim = if highlighted { theme::pill() } else { theme::muted() };
    let mark = if it.now { "● " } else { "  " };

    // the detail: max. half the row, a long path keeps its end (`worktree …/end`)
    let half = (row.width as usize / 2).max(20);

    let detail: String = if it.detail.width() > half {
        let (head, path) = it
            .detail
            .split_once(' ')
            .filter(|(word, _)| *word == "worktree")
            .map_or(("", it.detail.as_str()), |(word, path)| (word, path));

        let keep = half.saturating_sub(head.width() + 2);
        let tail: Vec<char> = path.chars().rev().take(keep).collect();
        let tail: String = tail.into_iter().rev().collect();

        if head.is_empty() {
            format!("…{tail}")
        } else {
            format!("{head} …{tail}")
        }
    } else {
        it.detail.clone()
    };

    draw_list_text(
        frame,
        out,
        j,
        it,
        &(detail),
        RowStyles {
            row,
            highlighted,
            style,
            dim,
            mark,
        },
    );
}

fn draw_list_text(
    frame: &mut Frame<'_>,
    out: &mut Vec<(Rect, usize)>,
    j: usize,
    it: &Row,
    detail: &String,
    settings: RowStyles<'_>,
) {
    let RowStyles {
        row,
        highlighted,
        style,
        dim,
        mark,
    } = settings;

    let room = (row.width as usize).saturating_sub(detail.width() + 6);

    let text: String = if it.text.width() > room {
        it.text.chars().take(room.saturating_sub(1)).chain(['…']).collect()
    } else {
        it.text.clone()
    };

    let pad = room.saturating_sub(text.width());

    let hit = if highlighted {
        style.add_modifier(Modifier::UNDERLINED)
    } else {
        style.fg(theme::pal().accent)
    };

    let mut spans = vec![Span::styled(format!(" {mark}"), style)];

    spans.extend(crate::ui::fuzzy::spans(&text, &it.marks, style, hit));
    spans.extend([
        Span::styled(" ".repeat(pad + 1), style),
        Span::styled(format!("{detail} "), dim),
    ]);
    let line = Line::from(spans);

    frame.render_widget(Paragraph::new(line).style(style), row);
    out.push((row, j));
}

#[cfg(test)]
#[path = "dropdown_tests.rs"]
mod tests;

#[derive(Clone, Copy)]
pub(crate) struct FrameState {
    pub up: bool,
    pub down: bool,
    pub active: bool,
}

fn beside_column(parent: Rect, stack: Rect, bounds: Rect, width: u16) -> Option<u16> {
    // right of the parent and of every open dropdown (a wider one below the parent: past it)
    let right = parent.right().max(stack.right());

    if right + width <= bounds.right() {
        Some(right)
    } else if stack.x >= bounds.x + width {
        // left of every open dropdown (left of the parent only: over the parent's parent)
        Some(stack.x - width)
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct RowStyles<'context> {
    row: Rect,
    highlighted: bool,
    style: Style,
    dim: Style,
    mark: &'context str,
}
