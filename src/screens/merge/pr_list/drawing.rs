use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::Paragraph,
};
use unicode_width::UnicodeWidthStr;

use super::filter_bar::FilterBar;
use super::filters::repo_label;
use super::{Entry, Meta, PrList, state_mark, theme};
use crate::ui::thread_card::fit;

/// The widest repo column.
const REPO_MAX: usize = 24;
const AUTHOR_MAX: usize = 16;

/// Rows over the PR rows: the head, the filter lines, 1 blank.
pub(super) fn head_rows(meta: &Meta) -> u16 {
    FilterBar::height(meta) + 2
}

pub(super) fn draw_now(list: &mut PrList, frame: &mut Frame, area: Rect, focused: bool) {
    list.rows.clear();

    if area.height < 2 {
        return;
    }

    let shown = list.shown();

    list.cursor = list.cursor.min(shown.len().saturating_sub(1));
    draw_header(list, frame, area, shown.len());
    let lines = Rect {
        y: area.y + 1,
        height: area.height - 1,
        ..area
    };

    list.bar.draw(frame, lines, &list.entries, &list.meta, focused);
    let head = head_rows(&list.meta);
    let area = Rect {
        y: area.y + head,
        height: area.height.saturating_sub(head),
        ..area
    };

    if shown.is_empty() {
        let message = if list.read.receiver.is_some() {
            "  reading…"
        } else {
            "  0 pull requests"
        };

        frame.render_widget(Paragraph::new(Line::styled(message, theme::muted())), area);
        return;
    }

    scroll_to_cursor(list, shown.len(), usize::from(area.height));
    let columns = Columns::of(list, &shown);
    let rows_on = focused && list.bar.line.is_none();

    for (at, &index) in shown
        .iter()
        .enumerate()
        .skip(list.offset)
        .take(usize::from(area.height))
    {
        let y = area.y + (at - list.offset) as u16;
        let rect = Rect { y, height: 1, ..area };

        let base = match (at == list.cursor, rows_on) {
            (true, true) => theme::pill(),
            (true, false) => theme::pill_dim(),
            _ => Style::default(),
        };

        draw_request(frame, &list.entries[index], &columns, rect, base);
        list.rows.push((rect, at));
    }
}

fn draw_header(list: &PrList, frame: &mut Frame, area: Rect, count: usize) {
    let state = if list.read.receiver.is_some() {
        "reading…".to_string()
    } else if let Some(error) = &list.read.error {
        format!("0 read: {error}")
    } else {
        list.read
            .at
            .map_or_default(|at| format!("read {}s ago", at.elapsed().as_secs()))
    };

    let mut head = vec![
        Span::styled(format!("pull requests · {count} "), theme::bold()),
        Span::styled(format!("· {state} · r: read again · enter: open"), theme::muted()),
    ];

    // an org with SAML SSO the gh token has 0 grant for: its PRs are not in the list
    if !list.meta.blocked.is_empty() {
        head.push(Span::styled(
            format!(" · 0 access (SSO): {} · gh auth refresh", list.meta.blocked.join(", ")),
            Style::default().fg(theme::pal().caution()),
        ));
    }

    let head = Line::from(head);

    frame.render_widget(Paragraph::new(head), Rect { height: 1, ..area });
}

fn scroll_to_cursor(list: &mut PrList, count: usize, height: usize) {
    // a key: the cursor in view; a mouse scroll: the view stays where the wheel put it
    if !list.free {
        if list.cursor < list.offset {
            list.offset = list.cursor;
        } else if list.cursor >= list.offset + height {
            list.offset = list.cursor + 1 - height;
        }
    }

    list.offset = list.offset.min(count.saturating_sub(height));
}

/// What every row of 1 draw shares.
struct Columns {
    /// The repo names show without their owner.
    short: bool,
    repo: usize,
    author: usize,
    /// Unix s.
    now: u64,
}

impl Columns {
    fn of(list: &PrList, shown: &[usize]) -> Columns {
        let short = list.bar.picked.short_repos();

        let widest = |text: &dyn Fn(&Entry) -> usize, max: usize| {
            shown
                .iter()
                .map(|&index| text(&list.entries[index]))
                .max()
                .unwrap_or(0)
                .min(max)
        };

        Columns {
            short,
            repo: widest(&|entry| repo_name(entry, short).width(), REPO_MAX),
            author: widest(&|entry| entry.item.author.width(), AUTHOR_MAX),
            now: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_secs()),
        }
    }
}

fn repo_name(entry: &Entry, short: bool) -> &str {
    repo_label(&entry.item.pr.repo, short)
}

/// How long ago THEN (unix s) was: `now`, `5m`, `3h`, `12d`, `4mo`, `2y`.
pub(super) fn ago(then: u64, now: u64) -> String {
    if then == 0 {
        return "?".into();
    }

    let secs = now.saturating_sub(then);

    match secs {
        0..60 => "now".into(),
        60..3_600 => format!("{}m", secs / 60),
        3_600..86_400 => format!("{}h", secs / 3_600),
        86_400..2_592_000 => format!("{}d", secs / 86_400),
        2_592_000..31_536_000 => format!("{}mo", secs / 2_592_000),
        _ => format!("{}y", secs / 31_536_000),
    }
}

/// The review of a PR: approved, changes requested, a review waits.
fn review_mark(review: &str) -> (&'static str, Color) {
    match review {
        "APPROVED" => ("✓", theme::pal().success()),
        "CHANGES_REQUESTED" => ("±", theme::pal().error()),
        "REVIEW_REQUIRED" => ("◷", theme::pal().subtext0),
        _ => (" ", theme::pal().subtext0),
    }
}

fn padded(text: &str, width: usize) -> String {
    let text = fit(text, width);
    let pad = width.saturating_sub(text.width());

    format!("{text}{}", " ".repeat(pad))
}

fn draw_request(frame: &mut Frame, entry: &Entry, columns: &Columns, rect: Rect, base: Style) {
    let item = &entry.item;
    let (mark, color) = state_mark(item.state);
    let (review, review_color) = review_mark(&item.review);
    let muted = base.fg(theme::pal().subtext0);
    let picked = base != Style::default();

    let thread = entry
        .thread
        .as_ref()
        .map_or_default(|thread| format!("  ⧉ {}", fit(thread.title.lines().next().unwrap_or_default(), 24)));

    let left = format!(
        "{}  #{:<6}",
        padded(repo_name(entry, columns.short), columns.repo),
        item.pr.number
    );
    let author = format!("  {}  ", padded(&item.author, columns.author));
    let age = format!("  {:>4}{thread} ", ago(item.updated, columns.now));
    let taken = 3 + left.width() + author.width() + 1 + age.width();
    let room = usize::from(rect.width).saturating_sub(taken);
    let title = padded(&item.title, room);

    let line = Line::from(vec![
        Span::styled(format!(" {mark} "), if picked { base } else { base.fg(color) }),
        Span::styled(left, muted),
        Span::styled(
            title,
            if picked {
                base.add_modifier(Modifier::BOLD)
            } else {
                base.fg(theme::pal().text)
            },
        ),
        Span::styled(author, muted),
        Span::styled(review, if picked { base } else { base.fg(review_color) }),
        Span::styled(age, muted),
    ]);

    frame.render_widget(Paragraph::new(line).style(base), rect);
}
