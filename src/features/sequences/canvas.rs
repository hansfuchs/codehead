//! The sequences tab's canvas: the trigger row, then 1 card per step, top to bottom; loops and
//! branches as dashed arcs right of the cards. The glyph says the kind; only the kinds that are
//! not an agent take a hue.
//!
//! ```text
//! ▶ start · new thread · /sequence
//!               │
//! ╭ ◆ agent ───────────── @DNA ╮
//! │ review-diff                │
//! │ second opinion     verdict │ ┄┐
//! ╰────────────────────────────╯  ┆
//!               │
//! ```

use std::collections::HashMap;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use unicode_width::UnicodeWidthStr;

use super::rail_arcs::{Arc, arcs, arcs_width};
use crate::engine::sequences::{Kind, Resolved};
use crate::ui::theme;

/// Rows a card takes, with the connector under it.
const CARD_ROWS: u16 = 5;

/// Rows the trigger takes: its line and the connector under it.
pub(crate) const TRIGGER_ROWS: u16 = 2;

const CARD_MAX: u16 = 46;
const CARD_MIN: u16 = 24;

/// A card's text: its top border, title and detail row.
#[derive(Clone, Debug, Default)]
pub(crate) struct Card {
    pub glyph: &'static str,
    pub kind: &'static str,
    pub hue: Option<Color>,
    /// Right on the top border: the guest (`@DNA`).
    pub who: String,
    pub title: String,
    pub detail: String,
    /// Right on the detail row.
    pub tag: String,
}

/// What the canvas shows: the CURSOR card (FOCUS: accent), from slot OFFSET (0: the trigger),
/// the steps with ERRORS in red.
pub(crate) struct View<'errors> {
    pub cursor: Option<usize>,
    pub focus: bool,
    pub offset: usize,
    pub errors: &'errors [usize],
}

/// Glyph, name and hue of a step KIND, the same on the canvas, the inspector and the picker: an
/// agent step is the plain case, in text; a hue marks what is not an agent.
pub(crate) fn kind_look(kind: Kind) -> (&'static str, &'static str, Color) {
    let pal = theme::pal();

    match kind {
        Kind::Agent => ("◆", "agent", pal.text),
        Kind::Check => ("$", "check", pal.green),
        Kind::If => ("◇", "if / else", pal.mauve),
        Kind::Gate => ("■", "gate", pal.yellow),
        Kind::Action => ("↑", "action", pal.teal),
    }
}

/// Rows per card in HEIGHT for LEN steps: with the connector under each when all fit, else 4
/// (cards stacked, 0 connector) so more fit before the canvas scrolls.
pub(crate) fn stride(height: u16, len: usize) -> u16 {
    let all = TRIGGER_ROWS + len as u16 * CARD_ROWS;

    if all <= height + 1 { CARD_ROWS } else { CARD_ROWS - 1 }
}

/// Slots (the trigger, then 1 per card) HEIGHT shows at least, for LEN steps: 1 row less when
/// some are cut (the `↓ 1 more` row).
pub(crate) fn slots(height: u16, len: usize) -> usize {
    let stride = stride(height, len);
    let height = height.saturating_sub(u16::from(slot_y(len, stride) + 4 > height));

    1 + usize::from((height.saturating_sub(slot_y(1, stride)) + stride - 4) / stride)
}

/// The row of SLOT (0: the trigger) below the canvas's top, STRIDE rows per card. Stacked cards
/// (STRIDE 4) drop the connector under the trigger too.
fn slot_y(slot: usize, stride: u16) -> u16 {
    let trigger = if stride == CARD_ROWS { TRIGGER_ROWS } else { 1 };

    match slot.checked_sub(1) {
        None => 0,
        Some(card) => trigger + card as u16 * stride,
    }
}

/// The card of the step at AT of NODES (an if names the steps its facts read, a check the step
/// it sends red back to).
pub(crate) fn card(nodes: &[Resolved], at: usize) -> Card {
    let node = &nodes[at];
    let (glyph, kind, hue) = kind_look(node.kind);

    let (detail, tag) = match node.kind {
        Kind::Agent => agent_lines(node),
        Kind::Check => (check_text(nodes, at), String::new()),
        Kind::If => if_lines(node, nodes),
        Kind::Gate if node.skip.is_empty() => ("your call".into(), String::new()),
        Kind::Gate => ("your call when red".into(), format!("skips if {}", facts(node, nodes))),
        Kind::Action => ("pushes the branch first".into(), String::new()),
    };

    Card {
        glyph,
        kind,
        hue: Some(hue),
        who: if node.agent.is_empty() {
            String::new()
        } else {
            format!("@{}", node.agent)
        },
        title: node.title.clone(),
        detail,
        tag,
    }
}

fn agent_lines(node: &Resolved) -> (String, String) {
    let first = |text: &str| {
        text.lines()
            .map(|line| line.trim_start_matches('#').trim())
            .find(|line| !line.is_empty() && *line != node.title)
            .map(str::to_string)
    };

    let detail = first(&node.done).or_else(|| first(&node.text)).unwrap_or_default();

    let check = (!node.check.is_empty()).then(|| format!("$ {}", node.check));
    let tags: Vec<String> = [
        node.verdict.then(|| "verdict".to_string()),
        check,
        node.gate.then(|| "gate".to_string()),
    ]
    .into_iter()
    .flatten()
    .collect();

    (detail, tags.join(" · "))
}

/// The facts an if or a gate (NODE) reads: `checks ✓ + review ✓`.
fn facts(node: &Resolved, nodes: &[Resolved]) -> String {
    let Some(branch) = &node.branch else {
        return String::new();
    };

    let facts: Vec<String> = branch
        .when
        .iter()
        .map(|(at, fact)| {
            let id = nodes.get(*at).map_or("?", |step| step.id.as_str());

            match fact.as_str() {
                "passed" | "pass" => format!("{id} ✓"),
                _ => format!("{id} {fact}"),
            }
        })
        .collect();

    facts.join(" + ")
}

fn if_lines(node: &Resolved, nodes: &[Resolved]) -> (String, String) {
    let Some(branch) = &node.branch else {
        return (String::new(), String::new());
    };

    let otherwise = branch
        .otherwise
        .and_then(|(to, _)| nodes.get(to))
        .map_or_else(String::new, |step| format!("else → {}", step.id));

    (facts(node, nodes), otherwise)
}

fn check_text(nodes: &[Resolved], at: usize) -> String {
    let worker = crate::engine::sequences::worker_above(nodes, at);

    format!(
        "red: back to {}",
        worker.map_or("the step above", |worker| nodes[worker].id.as_str())
    )
}

/// Draw the trigger and the cards of NODES in AREA, then their arcs. Returns the cards' rects:
/// (rect, node index).
pub(crate) fn draw(buf: &mut Buffer, area: Rect, nodes: &[Resolved], view: &View) -> Vec<(Rect, usize)> {
    let lanes = arcs(nodes, |_| 0);
    let room = area.width.saturating_sub(arcs_width(&lanes) + 12);
    let width = room.clamp(CARD_MIN.min(area.width), CARD_MAX.min(area.width));
    let stride = stride(area.height, nodes.len());
    let top = slot_y(view.offset, stride);

    // the last card's bottom below the canvas, or cards above it: 1 row says how many
    let cut = view.offset > 0 || slot_y(nodes.len(), stride) + 4 > top + area.height;
    let bottom = area.bottom() - u16::from(cut);
    let mut hits = Vec::new();

    if view.offset == 0 {
        draw_trigger(buf, area, width, stride == CARD_ROWS);
    }

    for at in view.offset.saturating_sub(1)..nodes.len() {
        let y = area.y + slot_y(at + 1, stride) - top;
        if y + 4 > bottom {
            break;
        }

        let rect = Rect::new(area.x, y, width, 4);

        draw_card(buf, rect, &card(nodes, at), border(view, at));
        hits.push((rect, at));

        if stride == CARD_ROWS && at + 1 < nodes.len() {
            draw_connector(buf, rect, area);
        }
    }

    let place = Place {
        area,
        right: area.x + width,
        offset: view.offset,
        stride,
        cursor: view.cursor,
    };

    draw_arcs(buf, place, &lanes);

    if cut {
        let shown = hits.last().map_or(0, |hit| hit.1 + 1);

        draw_more(buf, area, width, (view.offset.saturating_sub(1), nodes.len() - shown));
    }

    hits
}

/// `↑ 2 more · ↓ 1 more` on the last row of AREA, centered under cards WIDTH wide.
fn draw_more(buf: &mut Buffer, area: Rect, width: u16, (above, below): (usize, usize)) {
    let marks: Vec<String> = [(above, "↑"), (below, "↓")]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, arrow)| format!("{arrow} {count} more"))
        .collect();
    let text = marks.join(" · ");
    let x = area.x + (width / 2).saturating_sub(text.width() as u16 / 2);

    put(buf, x, area.bottom().saturating_sub(1), &text, theme::muted());
}

/// The trigger in 1 row on top of AREA: what starts a run, a CONNECTOR down to the cards WIDTH
/// wide.
fn draw_trigger(buf: &mut Buffer, area: Rect, width: u16, connector: bool) {
    let x = put(buf, area.x, area.y, "▶ start", theme::text());

    put(buf, x, area.y, " · new thread · /sequence", theme::muted());

    if connector && area.height > 1 {
        put(buf, area.x + width / 2, area.y + 1, "│", theme::line());
    }
}

/// The border of the card of node AT in VIEW.
fn border(view: &View, at: usize) -> Style {
    let on = view.cursor == Some(at);

    match at {
        at if view.errors.contains(&at) => Style::default().fg(theme::pal().error()),
        _ if on && view.focus => theme::accent_bold(),
        _ if on => theme::bold(),
        _ => theme::line(),
    }
}

/// A 4-row card in RECT, its border in BORDER.
pub(crate) fn draw_card(buf: &mut Buffer, rect: Rect, card: &Card, border: Style) {
    let inner = rect.width.saturating_sub(2);
    let right = rect.right().saturating_sub(1);
    let hue = card.hue.map_or_else(theme::muted, |hue| Style::default().fg(hue));

    edge(buf, rect, rect.y, ("╭", "╮"), border);
    edge(buf, rect, rect.y + 3, ("╰", "╯"), border);

    put(buf, rect.x + 1, rect.y, " ", border);
    let x = put(buf, rect.x + 2, rect.y, &format!("{} {}", card.glyph, card.kind), hue);

    put(buf, x, rect.y, " ", border);

    if !card.who.is_empty() {
        let who = format!(" {} ", card.who);
        let at = right.saturating_sub(who.width() as u16 + 1).max(x + 1);

        put(buf, at, rect.y, &who, hue);
    }

    for row in [rect.y + 1, rect.y + 2] {
        put(buf, rect.x, row, "│", border);
        put(buf, right, row, "│", border);
    }

    let fit = |text: &str| crate::ui::thread_card::fit(text, usize::from(inner.saturating_sub(2)));

    put(buf, rect.x + 2, rect.y + 1, &fit(&card.title), theme::bold());

    let tag = fit(&card.tag);
    let tag_x = right.saturating_sub(tag.width() as u16 + 1);

    // 2+ columns between detail and tag: 1 space reads as 1 sentence; the detail gets the `…`
    let gap = if tag.is_empty() { 1 } else { 2 };
    let room = usize::from(tag_x.saturating_sub(rect.x + 2 + gap));

    put(
        buf,
        rect.x + 2,
        rect.y + 2,
        &crate::ui::thread_card::fit(&card.detail, room),
        theme::muted(),
    );
    put(buf, tag_x, rect.y + 2, &tag, theme::text());
}

fn edge(buf: &mut Buffer, rect: Rect, y: u16, (left, right): (&str, &str), style: Style) {
    let line = "─".repeat(usize::from(rect.width.saturating_sub(2)));

    put(buf, rect.x, y, &format!("{left}{line}{right}"), style);
}

fn draw_connector(buf: &mut Buffer, rect: Rect, area: Rect) {
    let y = rect.bottom();

    if y < area.bottom() {
        put(buf, rect.x + rect.width / 2, y, "│", theme::line());
    }
}

/// Where the cards sit: their right edge, the first slot drawn, rows per card; the cursor's
/// arcs take the accent.
#[derive(Clone, Copy)]
struct Place {
    area: Rect,
    right: u16,
    offset: usize,
    stride: u16,
    cursor: Option<usize>,
}

impl Place {
    /// The row of NODE's ROW (1: title, 2: detail), clamped into the area when off screen.
    fn row(self, node: usize, row: u16) -> (u16, bool) {
        let slot = node + 1;
        let last = self.area.bottom().saturating_sub(1);

        if slot < self.offset {
            return (self.area.y, false);
        }

        let y = self.area.y + slot_y(slot, self.stride) - slot_y(self.offset, self.stride) + row;

        if y > last { (last, false) } else { (y, true) }
    }
}

fn draw_arcs(buf: &mut Buffer, place: Place, lanes: &[Arc]) {
    let mut labels: HashMap<u16, u16> = HashMap::new();
    let label_x = place.right + 1 + 3 * lanes.len() as u16;

    for (lane, arc) in lanes.iter().enumerate() {
        let style = if place.cursor.is_some_and(|at| at == arc.from || at == arc.to) {
            Style::default().fg(theme::pal().accent)
        } else {
            theme::muted()
        };

        let column = place.right + 2 + 3 * lane as u16;
        let from = place.row(arc.from, 2);
        let to = place.row(arc.to, 1);

        draw_lane(buf, place, column, (from, to), style);

        if from.1 {
            let x = labels.entry(from.0).or_insert(label_x);

            *x = put(buf, *x, from.0, &arc.label, style.add_modifier(Modifier::ITALIC)) + 2;
        }
    }
}

/// An arc's lane in COLUMN from FROM to TO (row, on screen): `┄` out of the source card, `◀`
/// into the target.
fn draw_lane(buf: &mut Buffer, place: Place, column: u16, (from, to): ((u16, bool), (u16, bool)), style: Style) {
    let (top, bottom) = (from.0.min(to.0), from.0.max(to.0));

    for y in top..=bottom {
        put(buf, column, y, "┆", style);
    }

    let corner = |y: u16| if y == top { "┐" } else { "┘" };
    let dashes = |len: u16| "┄".repeat(usize::from(len));

    if from.1 {
        put(buf, place.right, from.0, &dashes(column - place.right), style);
        put(buf, column, from.0, corner(from.0), style);
    }

    if to.1 {
        put(
            buf,
            place.right,
            to.0,
            &format!("◀{}", dashes(column - place.right - 1)),
            style,
        );
        put(buf, column, to.0, corner(to.0), style);
    }
}

/// TEXT at X, Y (clipped to the buffer). Returns the x after it.
fn put(buf: &mut Buffer, x: u16, y: u16, text: &str, style: Style) -> u16 {
    let area = buf.area;
    if y >= area.bottom() || x >= area.right() {
        return x;
    }

    let (end, _) = buf.set_stringn(x, y, text, usize::from(area.right() - x), style);

    end
}

#[cfg(test)]
#[path = "sequences_canvas_tests.rs"]
mod tests;
