pub(crate) use crate::domain::thread_card::{Card, filter, load, mark_seen, mark_seen_now};
use crate::ui::theme;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Widget};
/// "3m ago"-style age of unix ms AT.
pub(crate) fn ago(at: u64) -> String {
    if at == 0 {
        return String::new();
    }

    crate::domain::notes::ago(std::time::UNIX_EPOCH + std::time::Duration::from_millis(at))
}

/// Working wave frames (as the agent header), 1 per `WAVE_MS`.
pub(crate) const WAVE: [&str; 4] = ["░▒▓", "▒▓▒", "▓▒░", "▒░▒"];
pub(crate) const WAVE_MS: u128 = 150;

/// Rows of a card: an empty row (the gap to the card above), title, branch, status.
pub(crate) const CARD_H: u16 = 4;

/// S cut to W display columns (… at the cut).
pub(crate) fn fit(text: &str, width: usize) -> String {
    use unicode_width::UnicodeWidthChar;

    if unicode_width::UnicodeWidthStr::width(text) <= width {
        return text.to_string();
    }

    if width == 0 {
        return String::new();
    }

    let mut out = String::new();
    let mut used = 0;

    for character in text.chars() {
        let cw = character.width().unwrap_or(0);
        if used + cw + 1 > width {
            break;
        }

        out.push(character);
        used += cw;
    }

    out.push('…');

    out
}

/// CARD as a row in AREA: an empty row on top, then title and age, branch, status and tags.
/// 0 borders, 0 rules: the empty row parts 2 threads and stays empty.
pub(crate) fn draw_card(
    buf: &mut ratatui::buffer::Buffer,
    area: ratatui::layout::Rect,
    card: &Card,
    look: Look<'_>,
    tick: usize,
) {
    if area.width < 6 || area.height < CARD_H {
        return;
    }

    let body = ratatui::layout::Rect {
        x: area.x + 1,
        y: area.y + 1,
        width: area.width.saturating_sub(2),
        height: area.height - 1,
    };
    let lines = card_lines(card, look, body.width as usize, tick);

    Paragraph::new(lines).style(theme::text()).render(body, buf);

    let age = ago(card.activity);
    let age_x = body.right().saturating_sub(age.chars().count() as u16);

    buf.set_string(age_x, body.y, &age, theme::muted());

    if card.unread {
        buf.set_string(
            age_x.saturating_sub(if age.is_empty() { 1 } else { 2 }),
            body.y,
            "●",
            theme::fg(theme::pal().info()).add_modifier(Modifier::BOLD),
        );
    }

    // the cursor's row: solid on the accent; the open thread's row: the same while the cursor
    // is off the list, the accent's tint while the cursor is on another row
    let rows = ratatui::layout::Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };

    match (look.here, look.cursor) {
        (_, Cursor::On) | (true, Cursor::Off) => theme::highlight(buf, rows, theme::pal().accent),
        (true, Cursor::Elsewhere) => theme::picked(buf, rows, None, false),
        _ => {}
    }
}

/// The lines of CARD in WIDTH columns: title, branch, status and tags.
fn card_lines(card: &Card, look: Look<'_>, width: usize, tick: usize) -> Vec<Line<'static>> {
    let age = ago(card.activity).chars().count();

    // right of the title, on its row: the unread dot, the age
    let title_width = width
        .saturating_sub(if age > 0 { age + 1 } else { 0 })
        .saturating_sub(if card.unread { 2 } else { 0 })
        .saturating_sub(if look.mark.is_some() { 2 } else { 0 });

    let title_st = if card.unread || look.cursor == Cursor::On {
        theme::bold()
    } else {
        theme::text()
    };

    let mut title = title_line(card, title_width, title_st);

    // the select mark: on the title row, the title gives up its 2 columns
    if let Some(picked) = look.mark {
        title.spans.insert(0, mark_span(picked));
    }

    let place = Span::styled(fit(&work_place(card), width), theme::muted());

    vec![
        title,
        Line::from(place),
        Line::from(tagged_status(card, look.tags, tick)),
    ]
}

/// The branch CARD works on, else the folder it works in.
fn work_place(card: &Card) -> String {
    if !card.branch.is_empty() {
        return card.branch.clone();
    }

    card.dir
        .as_deref()
        .and_then(std::path::Path::file_name)
        .map_or_default(|name| name.to_string_lossy().into_owned())
}

/// `STATE · TAGS · usage`.
fn tagged_status(card: &Card, tags: &[Span<'static>], tick: usize) -> Vec<Span<'static>> {
    let mut status = card_status(card, tick);

    if !tags.is_empty() {
        status.push(Span::styled(" · ", theme::muted()));
        status.extend_from_slice(tags);
    }

    append_leftover(card, &mut status);
    append_usage(card, &mut status);

    status
}

fn mark_span(picked: bool) -> Span<'static> {
    if picked {
        Span::styled("◼ ", theme::accent_bold())
    } else {
        Span::styled("◻ ", theme::line())
    }
}

/// The title, and right of it `✎ unsent`: a message waits in the thread's prompt.
fn title_line(card: &Card, width: usize, style: ratatui::style::Style) -> Line<'static> {
    let tag = "✎ unsent";
    let tag_width = tag.chars().count();
    if !card.draft || width < tag_width + 8 {
        return Line::from(Span::styled(fit(&card.name(), width), style));
    }

    let title = fit(&card.name(), width - tag_width - 1);
    let gap = width - tag_width - unicode_width::UnicodeWidthStr::width(title.as_str());

    Line::from(vec![
        Span::styled(title, style),
        Span::raw(" ".repeat(gap)),
        Span::styled(tag, theme::fg(theme::pal().caution()).add_modifier(Modifier::BOLD)),
    ])
}

#[cfg(test)]
#[path = "thread_card_tests.rs"]
mod tests;

#[cfg(test)]
use crate::domain::thread_card::has_draft;

#[derive(Clone, Copy)]
pub(crate) struct Look<'tags> {
    pub cursor: Cursor,
    pub here: bool,
    /// Its tags (a note, its place in a chain): on the status row.
    pub tags: &'tags [Span<'static>],
    /// The select mark left of the title (manage mode): picked or not. `None`: 0 mark.
    pub mark: Option<bool>,
}

/// Where the list's cursor is, seen from a row.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cursor {
    /// The list has 0 keys.
    Off,
    /// The list has the keys, the cursor on another row.
    Elsewhere,
    /// On this row: accent bar, bold title.
    On,
}

fn card_status(card: &Card, tick: usize) -> Vec<Span<'static>> {
    let open = card.land.as_ref().filter(|land| land.open());

    if card.archived() {
        archived_status(card)
    } else if let Some(ship) =
        crate::domain::ship_status::get(&card.id).filter(crate::domain::ship_status::Status::running)
    {
        vec![
            Span::styled(
                format!("{} ", WAVE[tick % WAVE.len()]),
                theme::fg(theme::pal().progress()),
            ),
            Span::styled(ship.summary(), theme::muted()),
        ]
    } else if card.agents.blocked {
        vec![Span::styled("? blocked", theme::fg(theme::pal().attention()))]
    } else if card.agents.busy {
        let word = if card.agents.monitoring {
            "monitoring…"
        } else {
            "working…"
        };

        vec![
            Span::styled(
                format!("{} ", WAVE[tick % WAVE.len()]),
                theme::fg(theme::pal().progress()),
            ),
            Span::styled(word, theme::muted()),
        ]
    } else if card.completion.review && !card.shipped() {
        vec![Span::styled("▷ step to review", theme::fg(theme::pal().info()))]
    } else if let Some(mark) = card.mark {
        marked_status(mark)
    } else if let Some(land) = open {
        vec![Span::styled(
            format!("◇ {}", land.badge()),
            theme::fg(theme::pal().caution()),
        )]
    } else if let Some(land) = card.land.as_ref().filter(|_| card.shipped()) {
        let style = if *land == crate::domain::landed::Land::Landed {
            theme::fg(theme::pal().success())
        } else {
            theme::muted()
        };

        vec![Span::styled(format!("⇲ {}", land.badge()), style)]
    } else if card.stale(crate::engine::now_ms()) {
        stale_status(card)
    } else if card.agents.live == 0 {
        vec![Span::styled("◦ ended", theme::muted())]
    } else {
        vec![Span::styled("◦ idle", theme::muted())]
    }
}

/// `· 2 processes left`: what its ended agents left running.
fn append_leftover(card: &Card, status: &mut Vec<Span<'static>>) {
    let noun = if card.leftover == 1 { "process" } else { "processes" };

    if card.leftover > 0 && !card.archived() {
        status.push(Span::styled(
            format!(" · {} {noun} left", card.leftover),
            theme::fg(theme::pal().caution()),
        ));
    }
}

/// `· 12% · 340 MB · :3000 :5173`: what the thread's processes use (`process_usage`).
fn append_usage(card: &Card, status: &mut Vec<Span<'static>>) {
    let usage = &card.usage;
    if usage.processes == 0 || card.archived() {
        return;
    }

    let mut parts: Vec<String> = usage.cpu.map(|cpu| format!("{cpu}%")).into_iter().collect();

    if usage.rss_kib > 0 {
        parts.push(format!("{} MB", usage.rss_kib / 1024));
    }

    if !usage.ports.is_empty() {
        parts.push(
            usage
                .ports
                .iter()
                .map(|port| format!(":{port}"))
                .collect::<Vec<_>>()
                .join(" "),
        );
    }

    for part in parts {
        status.push(Span::styled(format!(" · {part}"), theme::muted()));
    }
}

/// The owner's status: it shows as marked (the git state below it can say otherwise).
fn marked_status(mark: crate::engine::store::Mark) -> Vec<Span<'static>> {
    let (text, color) = match mark.state {
        crate::engine::store::MarkState::Open => ("◇ open", theme::pal().caution()),
        crate::engine::store::MarkState::Shipped => ("⇲ shipped", theme::pal().success()),
    };

    vec![
        Span::styled(text, theme::fg(color)),
        Span::styled(" · marked", theme::muted()),
    ]
}

fn archived_status(card: &Card) -> Vec<Span<'static>> {
    let open = card.land.as_ref().filter(|land| land.open());
    let mut spans = vec![Span::styled("▣ archived", theme::muted())];

    if let Some(land) = open {
        spans.push(Span::styled(
            format!(" · ◇ {}", land.badge()),
            theme::fg(theme::pal().caution()),
        ));
    }

    spans
}

fn stale_status(card: &Card) -> Vec<Span<'static>> {
    let days = crate::domain::landed::archive_in_days(card.activity, crate::engine::now_ms());

    let what = if card.land == Some(crate::domain::landed::Land::Main) {
        "on main"
    } else {
        "0 code"
    };

    vec![Span::styled(
        format!("◌ {what} · auto-archive in {days}d"),
        theme::fg(theme::pal().caution()),
    )]
}
