//! A plan window (5 h, 7 d) as text and a dithered bar: the tokens box, the group headings of the
//! agent cards.

use ratatui::style::{Color, Style};
use ratatui::text::Span;
use unicode_width::UnicodeWidthStr;

use crate::engine::limits::Window;
use crate::ui::theme;

/// From this width a heading shows every window, below it the fullest one.
const ALL_WINDOWS: usize = 80;
/// Cells of a heading's bar: at most, at least (fewer: 0 bar).
const BAR: (usize, usize) = (12, 4);
/// Columns between 2 windows.
const GAP: usize = 4;
/// Seconds from which a number says how old it is.
const OLD: u64 = 3600;

/// The plan windows of LOGIN at NOW for a heading of WIDTH columns, ROOM of them free.
/// 0 window known: `0 plan windows`.
pub(crate) fn heading(windows: &[Window], login: &str, now: u64, width: usize, room: usize) -> Vec<Span<'static>> {
    let mut own: Vec<&Window> = windows.iter().filter(|window| window.harness == login).collect();

    if own.is_empty() {
        let note = Span::styled("0 plan windows", theme::muted());

        return if note.width() <= room { vec![note] } else { Vec::new() };
    }

    if width < ALL_WINDOWS {
        own.sort_by(|left, right| used_at(right, now).total_cmp(&used_at(left, now)));
        own.truncate(1);
    }

    let texts: Vec<[String; 3]> = own.iter().map(|window| texts(window, now)).collect();
    let fixed: usize = texts.iter().flatten().map(|text| text.width()).sum::<usize>() + GAP * (own.len() - 1);
    let bar = (room.saturating_sub(fixed) / own.len()).min(BAR.0);

    // too narrow for the text too: the next smaller heading, never a cut number
    if fixed > room {
        return Vec::new();
    }

    let mut spans = Vec::new();

    for (window, [tag, used, rest]) in own.iter().zip(texts) {
        if !spans.is_empty() {
            spans.push(Span::raw(" ".repeat(GAP)));
        }

        let pct = used_at(window, now);

        spans.push(Span::styled(tag, theme::muted()));

        if bar >= BAR.1 {
            spans.extend(window_bar(pct, 0.0, bar));
        }

        spans.push(Span::styled(used, used_style(pct)));
        spans.push(Span::styled(rest, theme::muted()));
    }

    spans
}

/// The used % of WINDOW at NOW: 0 once it reset since the last report.
fn used_at(window: &Window, now: u64) -> f64 {
    if window.resets.is_some_and(|at| at <= now) {
        0.0
    } else {
        window.pct
    }
}

/// `5h `, ` 38% used`, `  2h` (the time to the reset; an old number: ` · 3h ago`).
fn texts(window: &Window, now: u64) -> [String; 3] {
    let rest = match (window.seen, window.resets) {
        (_, Some(at)) if at <= now => "  new".to_string(),
        (Some(seen), _) if now.saturating_sub(seen) > OLD => format!(" · {} ago", until(now, seen)),
        (_, Some(at)) => format!("  {}", until(at, now)),
        (_, None) => String::new(),
    };

    [
        format!("{} ", self::window(&window.label)),
        format!(" {:.0}% used", used_at(window, now)),
        rest,
    ]
}

fn used_style(pct: f64) -> Style {
    if pct >= 90.0 {
        theme::fg(theme::pal().error())
    } else if pct >= 70.0 {
        theme::fg(theme::pal().caution())
    } else {
        theme::muted()
    }
}

/// Short name of plan window LABEL: `five_hour` → `5h`, `seven_day` → `7d`, `seven_day_opus` → `7d opus`.
pub(crate) fn window(label: &str) -> String {
    match label {
        "five_hour" => "5h".into(),
        "seven_day" | "week" => "7d".into(),
        other => match other.strip_prefix("seven_day_") {
            Some(rest) => format!("7d {}", rest.replace('_', " ")),
            None => other.replace('_', " "),
        },
    }
}

/// The time from NOW to the reset: `12m`, `2h`, `6d`.
pub(crate) fn until(reset_at: u64, now: u64) -> String {
    let remaining = reset_at.saturating_sub(now);

    match remaining {
        0..3600 => format!("{}m", remaining / 60),
        3600..86400 => format!("{}h", remaining / 3600),
        _ => format!("{}d", remaining / 86400),
    }
}

/// A plan window as a dithered bar of WIDTH cells: used on a solid gray (caution / error near the
/// limit), the next message's share `▒` in info, the rest `░`.
pub(crate) fn window_bar(pct: f64, share: f64, width: usize) -> Vec<Span<'static>> {
    let color = if pct >= 90.0 {
        theme::pal().error()
    } else if pct >= 70.0 {
        theme::pal().caution()
    } else {
        theme::pal().overlay0
    };

    dither_bar(pct, share, width, color)
}

/// A bar of WIDTH cells: PCT % solid USED (background), the SHARE % `▒` in info, the rest `░`.
pub(crate) fn dither_bar(pct: f64, share: f64, width: usize, used_color: Color) -> Vec<Span<'static>> {
    let cells = |percent: f64| ((percent.clamp(0.0, 100.0) / 100.0) * width as f64).round() as usize;
    let used = cells(pct).min(width);

    // a share > 0: 1 cell at least (visible)
    let share = if share > 0.0 {
        cells(share).max(1).min(width - used)
    } else {
        0
    };

    let rest = width - used - share;

    vec![
        Span::styled(" ".repeat(used), Style::default().bg(used_color)),
        Span::styled("▒".repeat(share), theme::fg(theme::pal().info())),
        Span::styled("░".repeat(rest), theme::line()),
    ]
}

#[cfg(test)]
#[path = "plan_window_tests.rs"]
mod tests;
