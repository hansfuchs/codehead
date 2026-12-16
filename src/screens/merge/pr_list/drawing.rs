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
use super::{Entry, PrList, state_mark, theme};
use crate::ui::thread_card::fit;

/// Columns from which a PR fits on 1 row of the list, its title readable.
const ROW_MIN: u16 = 100;
/// The widest repo column.
const REPO_MAX: usize = 24;
const AUTHOR_MAX: usize = 16;

/// Rows over the PR rows: the head (the sidebar: the orgs with 0 access on a row of their own),
/// the filter lines, 1 blank.
pub(super) fn head_rows(list: &PrList) -> u16 {
    FilterBar::height(&list.meta) + 2 + notice_rows(list) + space_rows(list)
}

/// The sidebar's head has 0 room for the orgs with 0 access: 1 row below it.
fn notice_rows(list: &PrList) -> u16 {
    u16::from(list.row_height > 1 && !list.meta.blocked.is_empty())
}

pub(super) fn draw_now(list: &mut PrList, frame: &mut Frame, area: Rect, focused: bool) {
    list.rows.clear();

    if area.height < 2 {
        return;
    }

    list.row_height = if list.narrow || area.width < ROW_MIN { 2 } else { 1 };

    let shown = list.shown();

    list.cursor = list.cursor.min(shown.len().saturating_sub(1));
    draw_header(list, frame, area, shown.len());

    // the head, the lines and the PR rows start in 1 column: 1 column in
    let top = 1 + notice_rows(list);
    let spaced = space_rows(list);
    let lines = Rect {
        x: area.x + 1,
        y: area.y + top + spaced,
        width: area.width.saturating_sub(2),
        height: area.height.saturating_sub(top + spaced),
    };
    let brief = list.row_height > 1;

    list.draw_space_row(
        frame,
        Rect {
            y: area.y + top,
            height: spaced,
            ..lines
        },
        focused,
    );
    list.bar.draw(frame, lines, (&list.entries, &list.meta), brief, focused);
    let head = head_rows(list);
    let area = Rect {
        y: area.y + head,
        height: area.height.saturating_sub(head),
        ..area
    };

    if shown.is_empty() {
        let message =
            reading_label(list).map_or_else(|| " 0 pull requests".to_string(), |reading| format!(" {reading}"));

        frame.render_widget(Paragraph::new(Line::styled(message, theme::muted())), area);
        return;
    }

    draw_rows(list, frame, area, &shown, focused);
}

fn draw_rows(list: &mut PrList, frame: &mut Frame, area: Rect, shown: &[usize], focused: bool) {
    let per = usize::from(list.row_height);
    let fit_rows = usize::from(area.height) / per;

    scroll_to_cursor(list, shown.len(), fit_rows);
    let columns = Columns::of(list, shown);
    let rows_on = focused && list.bar.line.is_none();

    for (at, &index) in shown.iter().enumerate().skip(list.offset).take(fit_rows) {
        let entry = &list.entries[index];
        let rect = Rect {
            y: area.y + ((at - list.offset) * per) as u16,
            height: per as u16,
            ..area
        };

        let base = match (at == list.cursor, rows_on) {
            (true, true) => theme::pill(),
            (true, false) => theme::pill_dim(),
            _ => Style::default(),
        };

        let under = frame.buffer_mut()[(rect.x, rect.y)].bg;

        if list.row_height > 1 {
            let opened = list.opened.as_ref() == Some(&entry.item.pr);

            draw_card(frame, entry, &columns, rect, base, opened);
        } else {
            draw_request(frame, entry, &columns, rect, base);
        }

        space_bar(list, frame, &entry.item, rect, under);
        list.rows.push((rect, at));
    }
}

/// A read on its way: a spinner and its seconds (GitHub's search takes its time; the owner sees
/// it work).
pub(super) fn reading_label(list: &PrList) -> Option<String> {
    list.read.receiver.as_ref()?;

    let seconds = list.read.at.map_or(0, |at| at.elapsed().as_secs());
    let spin = crate::ui::spinner::spin();

    Some(format!("{spin} reading… {seconds}s"))
}

/// The head's state: reading, the error of a read that failed, else the age of the last read
/// with the searches it missed.
fn read_state(list: &PrList) -> String {
    if let Some(reading) = reading_label(list) {
        return reading;
    }

    if let Some(error) = &list.read.error {
        return format!("0 read: {error} · r: read again");
    }

    let age = list
        .read
        .at
        .map_or_default(|at| format!("read {}s ago", at.elapsed().as_secs()));

    match list.meta.failed.as_slice() {
        [] => age,
        [error] => format!("{age} · 1 search failed: {error}"),
        [error, ..] => format!("{age} · {} searches failed: {error}", list.meta.failed.len()),
    }
}

fn draw_header(list: &PrList, frame: &mut Frame, area: Rect, count: usize) {
    let state = match crate::infra::gh::warning() {
        Some(low) => format!("{} · {low}", read_state(list)),
        None => read_state(list),
    };

    // the sidebar: 0 room for the keys (the hint row has them)
    let keys = if list.row_height > 1 {
        ""
    } else {
        "r: read again · enter: open"
    };

    // a thread's list has 0 read of its own, 0 state to name
    let read = match (state.as_str(), keys) {
        ("", "") => String::new(),
        (state, "") => format!(" · {state}"),
        ("", keys) => format!(" · {keys}"),
        (state, keys) => format!(" · {state} · {keys}"),
    };

    let title = Span::styled(format!(" pull requests · {count}"), theme::bold());
    let room = usize::from(area.width).saturating_sub(title.width());
    let mut head = vec![title, Span::styled(fit(&read, room), theme::muted())];

    // an org with SAML SSO the gh token has 0 grant for: its PRs are not in the list
    let notice = Span::styled(
        format!("0 access (SSO): {} · gh auth refresh", list.meta.blocked.join(", ")),
        Style::default().fg(theme::pal().caution()),
    );

    if notice_rows(list) == 1 {
        frame.render_widget(
            Paragraph::new(Line::from(notice)),
            Rect {
                x: area.x + 1,
                y: area.y + 1,
                width: area.width.saturating_sub(1),
                height: 1,
            },
        );
    } else if !list.meta.blocked.is_empty() {
        head.push(Span::styled(" · ", theme::muted()));
        head.push(notice);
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

/// A PR of the sidebar: its title, below it where it is, who wrote it, its review, its age.
/// OPENED: the host shows this PR.
fn draw_card(frame: &mut Frame, entry: &Entry, columns: &Columns, rect: Rect, base: Style, opened: bool) {
    let item = &entry.item;
    let (mark, color) = state_mark(item.state);
    let (review, review_color) = review_mark(&item.review);
    let muted = base.fg(theme::pal().subtext0);
    let picked = base != Style::default();

    // the picked PR: muted text on the pill's bg is hard to read
    let about_style = if picked { base } else { muted };
    let width = usize::from(rect.width);
    let age = ago(item.updated, columns.now);
    let place = format!(
        "{} #{} · {}",
        repo_name(entry, columns.short),
        item.pr.number,
        item.author
    );

    let title = Line::from(vec![
        Span::raw(" "),
        Span::styled(format!("{mark} "), if picked { base } else { base.fg(color) }),
        Span::styled(
            padded(&item.title, width.saturating_sub(4)),
            if picked || opened {
                base.add_modifier(Modifier::BOLD)
            } else {
                base.fg(theme::pal().text)
            },
        ),
    ]);
    let about = Line::from(vec![
        Span::styled(
            format!("   {}", padded(&place, width.saturating_sub(7 + age.width()))),
            about_style,
        ),
        Span::styled(format!(" {review} "), if picked { base } else { base.fg(review_color) }),
        Span::styled(format!("{age} "), about_style),
    ]);

    frame.render_widget(Paragraph::new(vec![title, about]).style(base), rect);

    // the open PR, the cursor on another: the accent's tint, as the open thread's card
    if opened && !picked {
        theme::picked(frame.buffer_mut(), rect, None, false);
    }
}

/// The row `space` over the filter lines: 1 with 1+ space.
fn space_rows(list: &PrList) -> u16 {
    u16::from(list.has_spaces())
}

/// The PR of a space: `▌` in its color in column 0 of RECT, on UNDER (the bg outside the pill).
fn space_bar(list: &PrList, frame: &mut Frame, item: &crate::infra::gh::Item, rect: Rect, under: Color) {
    let Some(color) = list
        .space_of(item)
        .and_then(|id| crate::ui::space_filter::color_of(&list.space_row.spaces, id))
    else {
        return;
    };

    let buf = frame.buffer_mut();
    let bounds = buf.area;

    for y in (rect.y..rect.bottom()).filter(|&y| bounds.contains(ratatui::layout::Position::new(rect.x, y))) {
        buf[(rect.x, y)].set_symbol("▌").set_fg(color).set_bg(under);
    }
}
