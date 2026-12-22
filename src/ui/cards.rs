//! Agent cards, as every screen shows them: grouped by harness and account, in as many columns as fit.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use unicode_width::UnicodeWidthStr;

use crate::domain::agents::{self, Agent};
use crate::engine::limits::Window;
use crate::ui::theme;

/// Rows of a card with a border.
pub(crate) const CARD_H: u16 = crate::ui::sprites::HEIGHT as u16 + 2;

/// A grid's card positions (agent index, x, virtual row of its top) and group headings (virtual row, text).
pub(crate) struct Grid {
    pub card_width: u16,
    pub heads: Vec<(usize, String)>,
    pub places: Vec<(usize, u16, usize)>,
    pub height: usize,
}

/// Indexes of AGENTS by harness and account (groups and agents A→Z), only the agents KEEP lets through.
pub(crate) fn groups(agents: &[Agent], keep: impl Fn(&Agent) -> bool) -> Vec<(String, Vec<usize>)> {
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> = std::collections::BTreeMap::default();

    for (i, agent) in agents.iter().enumerate() {
        if keep(agent) {
            groups.entry(agent.login()).or_default().push(i);
        }
    }

    groups
        .into_iter()
        .map(|(harness, mut group)| {
            group.sort_by_key(|&i| agents[i].name.to_lowercase());
            (harness, group)
        })
        .collect()
}

/// Q matches agent A: fuzzy over name, harness, model. Empty Q: every agent.
pub(crate) fn matches(agent: &Agent, query: &str) -> bool {
    let query = query.trim().to_lowercase();

    query.is_empty()
        || crate::domain::matcher::fuzzy(
            &query,
            &format!("{} {} {}", agent.name, agent.login(), agents::model_of(agent)),
        )
        .is_some()
}

/// Card width for text rows of `TEXT_W` columns: sprite, gaps, BORDER (2 columns + 1 space each side).
pub(crate) fn card_width(text_w: usize, border: bool) -> u16 {
    (text_w + crate::ui::sprites::WIDTH + if border { 6 } else { 3 }) as u16
}

/// Layout of GROUPS in WIDTH: per group a heading row, its card rows (`CARD_H` each), 1 blank row.
pub(crate) fn grid(groups: &[(String, Vec<usize>)], card_w: u16, card_h: u16, width: u16) -> Grid {
    grid_gap(groups, card_w, card_h, width, 1)
}

/// [`grid`] with 0 blank rows between the groups: bordered cards, the border parts them already.
pub(crate) fn tight_grid(groups: &[(String, Vec<usize>)], card_w: u16, card_h: u16, width: u16) -> Grid {
    grid_gap(groups, card_w, card_h, width, 0)
}

/// Layout of GROUPS in WIDTH: per group a heading row, its card rows (`CARD_H` each), GAP blank rows.
fn grid_gap(groups: &[(String, Vec<usize>)], card_w: u16, card_h: u16, width: u16, gap: usize) -> Grid {
    let card_w = card_w.min(width.max(1));
    let per_row = ((width + 1) / (card_w + 1)).max(1) as usize;
    let mut heads = Vec::new();
    let mut places = Vec::new();
    let mut y = 0usize;

    for (harness, group) in groups {
        heads.push((y, format!("{harness} · {}", group.len())));
        y += 1;

        for (slot, &i) in group.iter().enumerate() {
            let x = (slot % per_row) as u16 * (card_w + 1);

            places.push((i, x, y + slot / per_row * card_h as usize));
        }

        y += group.len().div_ceil(per_row) * card_h as usize + gap;
    }

    Grid {
        card_width: card_w,
        heads,
        places,
        height: y.saturating_sub(gap),
    }
}

/// 1st virtual row to show so that the card at TOP is in VIEW, its group heading too when right above it.
pub(crate) fn scroll(layout: &Grid, top: usize, card_h: u16, offset: usize, view: usize) -> usize {
    let bottom = top + card_h as usize;

    let top = if layout.heads.iter().any(|&(row, _)| row + 1 == top) {
        top - 1
    } else {
        top
    };

    let mut offset = offset;

    if top < offset {
        offset = top;
    } else if bottom > offset + view {
        offset = bottom.saturating_sub(view);
    }

    let offset = offset.min(layout.height.saturating_sub(view));

    // never start inside a card or a heading: `draw_grid` skips a cut card, its rows stay blank
    starts(layout)
        .into_iter()
        .find(|&start| start >= offset && start <= top)
        .unwrap_or(offset)
}

/// The virtual rows where a heading or a row of cards starts, ascending.
fn starts(layout: &Grid) -> Vec<usize> {
    let mut rows: Vec<usize> = layout
        .heads
        .iter()
        .map(|&(y, _)| y)
        .chain(layout.places.iter().map(|&(_, _, y)| y))
        .collect();

    rows.sort_unstable();
    rows.dedup();
    rows
}

/// Rows of a VIEW that `draw_grid` fills from OFFSET: the bottom of the last whole heading or card.
pub(crate) fn used(layout: &Grid, card_h: u16, offset: usize, view: usize) -> usize {
    let fits = |vy: usize, height: usize| vy >= offset && vy + height <= offset + view;

    // a heading counts with its 1st card row only: 0 dangling headings at the bottom
    let heads = layout
        .heads
        .iter()
        .filter(|&&(y, _)| fits(y, 1 + card_h as usize))
        .map(|&(y, _)| y + 1);
    let cards = layout
        .places
        .iter()
        .filter(|&&(_, _, y)| fits(y, card_h as usize))
        .map(|&(_, _, y)| y + card_h as usize);

    heads.chain(cards).max().map_or(0, |bottom| bottom - offset)
}

/// The grid in AREA from virtual row OFFSET: only cards in full view. Returns the drawn cards (clicks).
pub(crate) fn draw_grid(
    frame: &mut Frame,
    area: Rect,
    layout: &Grid,
    card_h: u16,
    offset: usize,
    plans: Option<&[Window]>,
    mut card: impl FnMut(&mut Frame, Rect, usize),
) -> Vec<(Rect, usize)> {
    let view = area.height as usize;
    let shown = |vy: usize, height: usize| vy >= offset && vy + height <= offset + view;

    for (vy, heading) in &layout.heads {
        if shown(*vy, 1) {
            let head_area = Rect {
                y: area.y + (vy - offset) as u16,
                height: 1,
                ..area
            };

            draw_heading(frame, head_area, heading, plans);
        }
    }

    let mut out = Vec::new();

    for &(i, x, vy) in &layout.places {
        if !shown(vy, card_h as usize) || x >= area.width {
            continue;
        }

        let card_area = Rect {
            x: area.x + x,
            y: area.y + (vy - offset) as u16,
            width: layout.card_width.min(area.width - x),
            height: card_h,
        };

        card(frame, card_area, i);
        out.push((card_area, i));
    }

    out
}

/// HEADING (`claude · 3`: the login, the count) left, the login's windows of PLANS right.
fn draw_heading(frame: &mut Frame, area: Rect, heading: &str, plans: Option<&[Window]>) {
    frame.render_widget(Paragraph::new(Line::styled(heading.to_string(), theme::bold())), area);

    let Some((windows, (login, _))) = plans.zip(heading.rsplit_once(" · ")) else {
        return;
    };

    let room = usize::from(area.width).saturating_sub(heading.width() + 3);
    let now = crate::engine::now_ms() / 1000;
    let usage = crate::ui::plan_window::heading(windows, login.trim(), now, usize::from(area.width), room);
    let width = usage.iter().map(Span::width).sum::<usize>() as u16;

    let right = Rect {
        x: area.right().saturating_sub(width + 1),
        width,
        ..area
    };

    frame.render_widget(Paragraph::new(Line::from(usage)), right);
}

/// `harness · model`, `harness@account · model`.
pub(crate) fn tech(agent: &Agent) -> String {
    let model = agents::model_of(agent);

    if model.is_empty() {
        agent.login()
    } else {
        format!("{} · {model}", agent.login())
    }
}

/// Effort row of AGENT: Claude Code's global `effortLevel` (CLAUDE) for claude agents, else its own.
pub(crate) fn effort(agent: &Agent, claude: &str) -> String {
    if agent.harness == "claude" {
        format!("effort {claude}")
    } else {
        "effort: harness".into()
    }
}

/// Look of 1 card.
pub(crate) struct Look<'a> {
    /// Cursor on it: the name on the accent pill, as every cursor; the sprite in the agent color.
    pub cur: bool,
    /// Picked: the whole card on a tint of the agent color, name + sprite in the agent color.
    pub lit: bool,
    /// An empty row above and below the text, 2 columns left. False: the text fills the card (the `@` dropdown).
    pub pad: bool,
    /// The sprite's animation: working (picked in the new-thread sidebar), else idle.
    pub state: crate::domain::avatar::Status,
    /// Right of the name: its mark (the pick order `2`, `default`).
    pub title: Option<Span<'a>>,
    /// Right of the model: the newer version it can go to (`↑ 5.6`).
    pub upgrade: Option<&'a str>,
}

/// Card of AGENT: sprite left, ROWS right (the 1st: the name). 0 borders: a padded card's empty rows part it.
/// Returns where the upgrade mark is (clicks).
pub(crate) fn draw(frame: &mut Frame, area: Rect, agent: &Agent, rows: &[String], look: Look) -> Option<Rect> {
    let color = agents::color(agent.color.as_deref());
    let lit = look.cur || look.lit;

    let inner = if look.pad {
        Rect {
            x: area.x + 2,
            y: area.y + 1,
            width: area.width.saturating_sub(3),
            height: area.height.saturating_sub(2),
        }
    } else {
        area
    };

    let name_st = match (look.cur, look.lit) {
        (true, _) => theme::pill().add_modifier(Modifier::BOLD),
        (false, true) => theme::fg(color).add_modifier(Modifier::BOLD),
        (false, false) => theme::bold(),
    };

    let row_st = if look.lit { theme::text() } else { theme::muted() };
    let room = (inner.width as usize).saturating_sub(crate::ui::sprites::WIDTH + 2);
    let mut side = side_rows(agent, rows, room, (name_st, row_st), look.title);
    let mark = look
        .upgrade
        .map(|mark| mark_row(&mut side[1], &rows[1], mark, room, row_st));
    let sprite = agents::sprite(agent).desynced(&agent.name);

    let ink = if lit { color } else { theme::pal().subtext0 };
    let lines: Vec<Line> = crate::ui::sprites::lines_as(&sprite, ink, look.state, side);

    // below the text: the cursor's pill keeps its own bg
    if look.lit {
        theme::fill_over(frame.buffer_mut(), area, theme::tint(color, theme::pal().base, 0.24));
    }

    frame.render_widget(Paragraph::new(lines), inner);

    mark.map(|(x, width)| {
        Rect {
            x: inner.x + crate::ui::sprites::WIDTH as u16 + x,
            y: inner.y + 1,
            width,
            height: 1,
        }
        .intersection(inner)
    })
}

/// SPANS of the model row TEXT with the upgrade MARK right of it. Returns the mark's column and width.
fn mark_row(spans: &mut Vec<Span<'static>>, text: &str, mark: &str, room: usize, style: Style) -> (u16, u16) {
    let text = crate::ui::thread_card::fit(text, room.saturating_sub(mark.width() + 1));
    let column = text.width() + 3;

    *spans = vec![
        Span::styled(format!("  {text} "), style),
        Span::styled(mark.to_string(), theme::accent()),
    ];

    (column as u16, mark.width() as u16)
}

/// The text right of the sprite. The name row gets `⚠ unsandboxed` when off; a sandboxed agent: 0 badge.
fn side_rows(
    agent: &Agent,
    rows: &[String],
    room: usize,
    (name_st, row_st): (Style, Style),
    title: Option<Span<'_>>,
) -> Vec<Vec<Span<'static>>> {
    let badge = crate::infra::sandbox::status(agent.unsandboxed).filter(|status| !status.on());
    let mark = title.map(|span| Span::styled(format!(" {}", span.content.trim()), span.style));
    let mark_w = mark.as_ref().map_or(0, |span| span.content.width() + 1);

    rows.iter()
        .enumerate()
        .map(|(i, row)| {
            if i > 0 {
                return vec![Span::styled(
                    format!("  {}", crate::ui::thread_card::fit(row, room)),
                    row_st,
                )];
            }

            let mut spans = vec![Span::raw(" ")];

            match badge.as_ref() {
                Some(status) => spans.extend(badged_row(row, room.saturating_sub(mark_w), status, name_st)),
                None => spans.push(name_span(row, room.saturating_sub(mark_w), name_st)),
            }

            // the mark right of the name, before the badge
            if let Some(mark) = mark.clone() {
                spans.insert(2, mark);
            }

            spans
        })
        .collect()
}

/// NAME in ROOM columns, 1 space on each side: the cursor's pill has a margin.
fn name_span(name: &str, room: usize, style: Style) -> Span<'static> {
    Span::styled(format!(" {} ", crate::ui::thread_card::fit(name, room)), style)
}

/// The name row with STATUS's sandbox badge: on this row as it is short, the harness row stays whole.
fn badged_row(row: &str, room: usize, status: &crate::infra::sandbox::Status, row_style: Style) -> Vec<Span<'static>> {
    let badge = status.badge();

    let style = if status.on() {
        theme::muted()
    } else {
        theme::fg(theme::pal().yellow)
    };

    // the name first: a long one leaves the badge its mark alone
    let whole = row.width() + 2 + badge.width() <= room;
    let badge: String = if whole { badge } else { badge.chars().take(1).collect() };
    let text_room = room.saturating_sub(badge.width() + 2);

    vec![
        name_span(row, text_room, row_style),
        Span::styled(format!(" {badge}"), style),
    ]
}

/// Widest text row of ROWS, clamped to 10..=24 columns.
pub(crate) fn text_width<'a>(rows: impl Iterator<Item = &'a String>) -> usize {
    rows.map(|row| row.width()).max().unwrap_or(0).clamp(10, 24)
}

#[cfg(test)]
#[path = "cards_tests.rs"]
mod tests;
