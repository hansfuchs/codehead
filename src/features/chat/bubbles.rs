use super::{
    Attachment, Color, Drawn, Line, Modifier, Row, Span, Style, UnicodeWidthChar, UnicodeWidthStr, attachments,
    clip_row, clock, link_markers, markdown, memo, theme,
};
use crate::ui::padding;

/// The box of the owner's message BODY in a WIDTH wide stream: (box width, cols left of it).
/// Content-sized (max. an agent's box), wide enough for the STAMP (+ `to_note`) in its top border.
fn owner_box(width: usize, body: &str, to_note: &str, stamp: &str) -> (usize, usize) {
    let cap = width.min(super::draw_bubbles::AGENT_WIDTH);
    let want = body
        .lines()
        .map(|line| line.replace('\t', "    ").width())
        .max()
        .unwrap_or(0)
        + 4;
    let bw = want
        .max(stamp.width() + 6)
        .max(if to_note.is_empty() {
            0
        } else {
            to_note.width() + stamp.width() + 9
        })
        .min(cap)
        .max(8);

    (bw, width - bw)
}

/// The style of an owner bubble: its bg.
fn owner_style() -> Style {
    Style::default().bg(theme::pal().surface1)
}

/// The left bar of an owner bubble LEFT cols in: the pad, then the bubble's 2 columns of padding.
fn owner_bar(left: usize) -> [Span<'static>; 2] {
    [Span::raw(padding::spaces(left)), Span::styled("  ", owner_style())]
}

/// The markdown body of the owner's message TEXT as `owner_bubble` lays it out (`memo::warm_markdown`).
pub(super) fn owner_job<'text>(width: usize, text: &'text str, to_note: &str, ts: u64) -> memo::Job<'text> {
    let body = crate::domain::chat::attachments(text).0.trim_end();
    let (bw, left) = owner_box(width, body, to_note, &clock(ts));

    (body, left + bw - 2, owner_bar(left).to_vec())
}

/// The owner's message TEXT as a bubble on the right of a W wide stream: content-sized (max. an agent's box),
/// the time (+ `TO_NOTE`) in its 1st row, a blank last row, attached files below it.
pub(super) fn owner_bubble(drawn: &mut Drawn, width: usize, text: &str, to_note: &str, ts: u64) {
    let (body, files) = attachments(text);
    let body = body.trim_end();
    let stamp = clock(ts);
    let (bw, left) = owner_box(width, body, to_note, &stamp);
    let bar = owner_bar(left);
    let border = owner_style();
    let pad = bar[0].clone();

    let lead = if to_note.is_empty() {
        Vec::new()
    } else {
        vec![Span::styled(to_note.to_string(), theme::muted())]
    };

    let top = head_row(bw, border, lead, &stamp);
    let mut rows = vec![framed(Line::from([vec![pad.clone()], top.line.spans].concat()))];

    // 0 blank row below the 1st row and above the last row
    rows.extend(memo::markdown(body, left + bw - 2, &bar));
    link_markers(&mut rows[1..], &files);

    finish_owner_bubble(drawn, width, &files, OwnerBubbleLayout { bw, left, border, pad }, rows);
}

fn finish_owner_bubble(
    drawn: &mut Drawn,
    width: usize,
    files: &[Attachment],
    context: OwnerBubbleLayout,
    rows: Vec<Row>,
) {
    let OwnerBubbleLayout { bw, left, border, pad } = context;

    for mut row in rows {
        let rw = padding::width(&row.line);

        row.line
            .spans
            .push(Span::styled(padding::spaces((left + bw).saturating_sub(rw)), border));
        fill_bg(&mut row, border.bg, 1);
        drawn.rows.push(row);
    }

    // the last row: blank, the box's bottom padding
    drawn
        .rows
        .push(framed(Line::from(vec![pad, Span::styled(padding::spaces(bw), border)])));

    drawn.rows.extend(
        files
            .iter()
            .map(|file| clip_row(file, file.name(), theme::muted(), width)),
    );
}
/// A divider in an agent's box of width W: `──────── 13:42` in STYLE's rule color, the time where
/// the box's 1st row has it.
pub(super) fn minute_divider(width: usize, style: Style, at: &str) -> Row {
    let fill = width.saturating_sub(2 + 2 + at.width() + 2);

    framed(Line::from(vec![
        Span::styled("  ", style),
        Span::styled("─".repeat(fill), style),
        Span::styled("  ", style),
        Span::styled(at.to_string(), theme::muted()),
        Span::styled("  ", style),
    ]))
}
/// The name of a sub-thread's end whose agent is unknown.
pub(super) const KID: &str = "subthread";
/// The tag next to AGENT of a sub-thread's end: ` subthread` (0 for agent KID), its state if not
/// done.
pub(super) fn kid_tag(agent: &str, state: &str) -> Vec<Span<'static>> {
    let mut out = Vec::new();

    if agent != KID {
        out.push(Span::styled(" subthread", theme::muted()));
    }

    if state != "done" {
        out.push(Span::styled(
            format!(" · {state}"),
            Style::default().fg(theme::pal().error()),
        ));
    }

    out
}
/// The body of a sub-thread's end at WIDTH: its task (1 muted row), its result (markdown) or why
/// it ended.
pub(super) fn kid_rows(title: &str, state: &str, text: &str, width: usize, bar: &[Span<'static>]) -> Vec<Row> {
    let mut rows = Vec::new();

    if !title.trim().is_empty() {
        let max = width
            .saturating_sub(bar.iter().map(|span| span.content.width()).sum::<usize>() + 4)
            .max(1);

        let task = if title.chars().count() > max {
            title.chars().take(max - 1).collect::<String>() + "…"
        } else {
            title.to_string()
        };

        rows.extend(markdown::plain(
            &format!("↳ “{task}”"),
            width,
            theme::muted().add_modifier(Modifier::ITALIC),
            bar,
        ));
        rows.push(Row::plain(Line::from(bar.to_vec())));
    }

    if state == "done" {
        rows.extend(memo::markdown(text.trim_end(), width, bar));
    } else {
        rows.extend(markdown::plain(
            text.trim_end(),
            width,
            Style::default().fg(theme::pal().error()),
            bar,
        ));
    }

    rows
}
/// The style of a box in COLOR: its bg (COLOR faint on the stream's bg), its rules (COLOR faint
/// on the box's bg).
pub(super) fn box_style(color: Color) -> Style {
    let bg = theme::tint(color, theme::pal().base, 0.06);

    Style::default().fg(theme::tint(color, bg, 0.18)).bg(bg)
}
/// The box's bg on every span of ROW from SKIP on that has 0 bg of its own (code blocks keep
/// theirs).
pub(super) fn fill_bg(row: &mut Row, bg: Option<Color>, skip: usize) {
    for span in row.line.spans.iter_mut().skip(skip) {
        if span.style.bg.is_none() {
            span.style.bg = bg;
        }
    }
}
/// The 1st row of a box of width W: LEFT (cut to fit), RIGHT (a time) 2 columns in from the
/// right end.
pub(super) fn head_row(width: usize, style: Style, left: Vec<Span<'static>>, right: &str) -> Row {
    let rw = if right.is_empty() { 0 } else { right.width() + 1 };
    let left = cut_spans(left, width.saturating_sub(2 + rw + 2).max(1));
    let lw: usize = left.iter().map(|span| span.content.width()).sum();
    let mut spans = vec![Span::styled("  ", style)];

    spans.extend(left);
    spans.push(Span::styled(
        padding::spaces(width.saturating_sub(2 + lw + right.width() + 2)),
        style,
    ));

    if rw > 0 {
        spans.push(Span::styled(right.to_string(), theme::muted()));
    }

    spans.push(Span::styled("  ", style));

    framed(Line::from(spans))
}
/// LINE as a box's frame row: 0 text a selection copies.
fn framed(line: Line<'static>) -> Row {
    Row {
        line,
        frame: true,
        ..Default::default()
    }
}
/// The last row of a box of width W: NAME (the agent's, cut to fit), WAVE free columns right of
/// it (the agent's progress). Returns the row and the column of the wave.
pub(super) fn name_row(width: usize, style: Style, name: Vec<Span<'static>>, wave: usize) -> (Row, u16) {
    let room = if wave > 0 { wave + 2 } else { 0 };
    let name = cut_spans(name, width.saturating_sub(2 + room + 2).max(1));
    let used = 2 + name.iter().map(|span| span.content.width()).sum::<usize>();
    let mut spans = vec![Span::styled("  ", style)];

    spans.extend(name);
    spans.push(Span::styled(padding::spaces(width.saturating_sub(used)), style));

    (framed(Line::from(spans)), (used + 2) as u16)
}

/// LEFT cut to ROOM columns, its last char `…` when cut.
pub(super) fn cut_spans(left: Vec<Span<'static>>, room: usize) -> Vec<Span<'static>> {
    if left.iter().map(|span| span.content.width()).sum::<usize>() <= room {
        return left;
    }

    let mut out = Vec::new();
    let mut used = 0;

    for span in left {
        let sw = span.content.width();

        if used + sw < room {
            used += sw;
            out.push(span);
            continue;
        }

        let mut text = cut_span_text(&span, room, &mut used);

        text.push('…');
        out.push(Span::styled(text, span.style));
        break;
    }

    out
}

pub(super) struct OwnerBubbleLayout {
    pub(super) bw: usize,
    pub(super) left: usize,
    pub(super) border: Style,
    pub(super) pad: Span<'static>,
}

fn cut_span_text(span: &Span<'static>, room: usize, used: &mut usize) -> String {
    let mut text = String::new();

    for character in span.content.chars() {
        let width = character.width().unwrap_or(0);

        if *used + width + 1 > room {
            break;
        }

        *used += width;
        text.push(character);
    }

    text
}
