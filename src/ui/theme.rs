//! codehead's palette: the base16 / catppuccin slot model (surfaces, overlay, text ramp, 1
//! accent, 7 hues) as a preset (ember, lavender, coral, amber, paper) + overrides, with roles over the
//! hues, pills, panels, 0 cursor glyph. Every cell has a solid bg: `base` (`backdrop`, the last
//! step of a frame), `section` for the parts next to the main one (a sidebar, a bar).

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use std::fmt::Write as FormatWrite;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;

/// Hover: solid pal().surface1 bg on the cells of R (accent cells, like the selection pill, kept).
pub(crate) fn hover(buf: &mut Buffer, area: Rect) {
    solid(buf, area, pal().surface1);
}

/// AREA from 1 column further left: the bg of a row (a pill, a chip) whose text starts at AREA's x.
pub(crate) fn outdent(area: Rect) -> Rect {
    let x = area.x.saturating_sub(1);

    Rect {
        x,
        width: area.right() - x,
        ..area
    }
}

/// The focused row R of a form: the hover's bg on the whole row, its label in accent; the 1
/// cursor in it is the pill of its chosen value (a choice row) or the input's cursor.
pub(crate) fn focus_row(buf: &mut Buffer, area: Rect) {
    hover(buf, area);
}

/// The cursor row R of a list whose keys are in a pane next to it (a click opened its file
/// there): solid pal().surface2, a step above the hover, accent cells kept.
pub(crate) fn cursor_row_idle(buf: &mut Buffer, area: Rect) {
    solid(buf, area, pal().surface2);
}

/// COLOR as the bg of the cells of R, accent cells kept.
fn solid(buf: &mut Buffer, area: Rect, color: Color) {
    let clipped = area.intersection(buf.area);

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            solid_cell(buf, x, y, color);
        }
    }
}

/// The cursor row R of a list: on the accent (the text `on_accent`), as the menu rows. Accent
/// text in it (filter marks): underlined, else it would vanish.
pub(crate) fn cursor_row(buf: &mut Buffer, area: Rect) {
    highlight(buf, area, pal().accent);
}

/// The 1 highlight of a row or a card R: a solid bg in COLOR (an agent's color, else the
/// accent), its text `on_accent`. Text in COLOR: bold, else it would vanish.
pub(crate) fn highlight(buf: &mut Buffer, area: Rect, color: Color) {
    let clipped = area.intersection(buf.area);

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            highlight_cell(buf, x, y, color);
        }
    }
}

pub(crate) fn text() -> Style {
    Style::default().fg(pal().text)
}
pub(crate) fn muted() -> Style {
    Style::default().fg(pal().subtext0)
}
/// Shell mode (`!` in the prompt): its marks, its border. A caution: it runs commands.
pub(crate) fn shell() -> Color {
    pal().caution()
}

pub(crate) fn line() -> Style {
    Style::default().fg(pal().overlay0)
}
/// Text in COLOR (a role): `fg(pal().error())`.
pub(crate) fn fg(color: Color) -> Style {
    Style::default().fg(color)
}
pub(crate) fn accent() -> Style {
    Style::default().fg(pal().accent)
}
pub(crate) fn bold() -> Style {
    Style::default().fg(pal().text).add_modifier(Modifier::BOLD)
}
pub(crate) fn accent_bold() -> Style {
    accent().add_modifier(Modifier::BOLD)
}
/// A tab of a tab row, the 1 look per state on every screen: the picked tab of the row that has
/// the keys → the accent pill (the cursor: keys act here); picked, 0 keys → accent text,
/// underlined, 0 bg (the tab in view); else muted.
pub(crate) fn tab(picked: bool, focused: bool) -> Style {
    match (picked, focused) {
        (true, true) => pill().add_modifier(Modifier::BOLD),
        (true, false) => accent().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        _ => muted(),
    }
}
/// Selection pill: full row, accent bg, dark text.
pub(crate) fn pill() -> Style {
    Style::default().bg(pal().accent).fg(pal().on_accent)
}
/// The selection pill of a list without the focus: panel bg, accent text.
pub(crate) fn pill_dim() -> Style {
    Style::default().bg(pal().surface0).fg(pal().accent)
}
pub(crate) fn panel() -> Style {
    Style::default().bg(pal().surface0).fg(pal().text)
}
/// The bg of a part of the screen next to the main one (a sidebar, a bar): between `base` and
/// `surface0`.
pub(crate) fn section() -> Color {
    tint(pal().surface0, pal().base, 0.5)
}

/// COLOR as the bg of R: every cell with 0 bg of its own (pills, inputs, hovers keep theirs).
pub(crate) fn fill(buf: &mut Buffer, area: Rect, color: Color) {
    let clipped = area.intersection(buf.area);

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            fill_cell(buf, x, y, color);
        }
    }
}

/// COLOR as the bg of every cell in AREA, a bg of its own or not.
pub(crate) fn fill_over(buf: &mut Buffer, area: Rect, color: Color) {
    let clipped = area.intersection(buf.area);

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            buf[(x, y)].set_bg(color);
        }
    }
}

/// The last step of a frame: `base` on every cell with 0 bg of its own, so the screen has the
/// scheme's bg in every terminal.
pub(crate) fn backdrop(buf: &mut Buffer) {
    fill(buf, buf.area, pal().base);
}

fn fill_cell(buf: &mut Buffer, x: u16, y: u16, color: Color) {
    if let Some(cell) = buf.cell_mut((x, y))
        && cell.bg == Color::Reset
    {
        cell.set_bg(color);
    }
}

/// A picked row (of a multi-pick) in R: the accent's tint as bg, `▌` in the accent at BAR (a
/// column of R, else 0 bar). Cells with a bg of their own keep it when `KEEP_BG`.
pub(crate) fn picked(buf: &mut Buffer, area: Rect, bar: Option<u16>, keep_bg: bool) {
    let clipped = area.intersection(buf.area);
    let bg = tint(pal().accent, pal().surface0, 0.28);

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            picked_cell(buf, x, y, bar, keep_bg, bg);
        }

        if let Some(x) = bar
            && let Some(cell) = buf.cell_mut((x, y))
        {
            cell.set_symbol("▌").set_fg(pal().accent);
        }
    }
}

/// The backdrop of a modal: every cell of R faded halfway into `base`, so the modal drawn next
/// stands out. Default colors (Reset) fade from `text` / stay the terminal's bg.
pub(crate) fn dim(buf: &mut Buffer, area: Rect) {
    let clipped = area.intersection(buf.area);
    let palette = pal();

    for y in clipped.top()..clipped.bottom() {
        for x in clipped.left()..clipped.right() {
            dim_cell(buf, x, y, &palette);
        }
    }
}
/// The hint line without the hints at its end that do not fit in `width`.
pub(crate) fn fit_hints(mut hint_line: &str, width: u16) -> &str {
    while unicode_width::UnicodeWidthStr::width(hint_line) > usize::from(width) {
        let Some((kept, _)) = hint_line.rsplit_once(" · ") else {
            return "";
        };

        hint_line = kept;
    }

    hint_line
}

/// Key hints in the border of a frame WIDTH columns wide: the hints that fit, 1 blank around them.
pub(crate) fn frame_hints(hint_line: &str, width: u16) -> ratatui::text::Line<'static> {
    let kept = fit_hints(hint_line.trim(), width.saturating_sub(4));
    if kept.is_empty() {
        return ratatui::text::Line::default();
    }

    ratatui::text::Line::styled(format!(" {kept} "), muted())
}

/// A toast in `room` columns: whole parts of it, else its start.
pub(crate) fn fit_toast(toast: &str, room: u16) -> String {
    let parts = fit_hints(toast, room);
    if !parts.is_empty() {
        return parts.to_string();
    }

    let mut used = 1;

    toast
        .chars()
        .take_while(|glyph| {
            used += unicode_width::UnicodeWidthChar::width(*glyph).unwrap_or(0);
            used <= usize::from(room)
        })
        .chain(['…'])
        .collect()
}

/// The way out of the mode the keys are in, the first hint of a line: it stays next to a toast.
pub(crate) fn way_out(hint_line: &str) -> &str {
    hint_line.split(" · ").next().unwrap_or_default()
}

/// A key hint line (`key: label · key label · …`) as spans: each key in text, its label and the
/// ` · ` between in muted. A key: the text before `: `, else the 1st word.
pub(crate) fn hints(hint_line: &str) -> Vec<ratatui::text::Span<'static>> {
    use ratatui::text::Span;
    let mut out = Vec::new();

    for (i, item) in hint_line.split(" · ").enumerate() {
        if i > 0 {
            out.push(Span::styled(" · ", muted()));
        }

        let (key, rest) = match item.find(": ") {
            Some(at) => item.split_at(at),
            None => item.split_at(
                item.trim_start()
                    .find(' ')
                    .map_or(item.len(), |at| at + item.len() - item.trim_start().len()),
            ),
        };

        out.push(Span::styled(key.to_string(), text()));
        out.push(Span::styled(rest.to_string(), muted()));
    }

    out
}

/// A mode the keys are in, as a badge at the left of the key hint row: its label in capitals
/// (` SHELL `), then 1 blank. A neutral mode: surface1 bg, text; a risky one (shell): the
/// caution bg, `on_accent` text.
pub(crate) fn mode_badge(label: &str, risky: bool) -> Vec<ratatui::text::Span<'static>> {
    use ratatui::text::Span;

    let style = if risky {
        Style::default().bg(pal().caution()).fg(pal().on_accent)
    } else {
        Style::default().bg(pal().surface1).fg(pal().text)
    };

    vec![
        Span::styled(
            format!(" {} ", label.to_uppercase()),
            style.add_modifier(Modifier::BOLD),
        ),
        Span::raw(" "),
    ]
}

/// Count badge: readable on the normal row and on the pill row.
pub(crate) fn badge(on_pill: bool) -> Style {
    if on_pill {
        Style::default()
            .bg(pal().on_accent)
            .fg(pal().accent)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default()
            .bg(pal().accent)
            .fg(pal().on_accent)
            .add_modifier(Modifier::BOLD)
    }
}

/// Ask the terminal (raw mode, before any other read) for palette colors 0-15. A DA1 query
/// ends the replies; 0 reply in 200ms: xterm's colors.
pub(crate) fn query_palette() {
    if PALETTE.get().is_some() {
        return;
    }

    let mut colors = XTERM;

    if let Ok(mut tty) = std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty") {
        let query = palette_query();

        if tty.write_all(query.as_bytes()).is_ok() {
            read_palette(&mut tty, &mut colors);
        }
    }

    let _ = PALETTE.set(colors);
}

fn da1_seen(bytes: &[u8]) -> bool {
    bytes
        .windows(3)
        .enumerate()
        .any(|(i, window)| window == b"\x1b[?" && bytes[i..].contains(&b'c'))
}

/// `ESC ] 4 ; N ; rgb:RRRR/GGGG/BBBB` replies → (N, rgb), 1-4 hex digits per channel; the
/// default fg (`ESC ] 10`) → 16, the default bg (`ESC ] 11`) → 17.
fn parse_osc4(text: &str) -> Vec<(usize, (u8, u8, u8))> {
    let re =
        regex::Regex::new(r"\x1b\](?:4;(\d+)|(1[01]));rgb:([0-9a-fA-F]{1,4})/([0-9a-fA-F]{1,4})/([0-9a-fA-F]{1,4})")
            .expect("valid regex");

    let ch = |hex: &str| -> u8 {
        let value = u32::from_str_radix(hex, 16).unwrap_or(0);
        let max = (1u32 << (4 * hex.len())) - 1;

        (value * 255 / max.max(1)) as u8
    };

    re.captures_iter(text)
        .filter_map(|captures| {
            let i: usize = match captures.get(1) {
                Some(number) => number.as_str().parse().ok()?,
                None => 6 + captures[2].parse::<usize>().ok()?,
            };

            (i < 18).then(|| (i, (ch(&captures[3]), ch(&captures[4]), ch(&captures[5]))))
        })
        .collect()
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;

pub(crate) use crate::domain::palette::*;

fn solid_cell(buf: &mut Buffer, x: u16, y: u16, color: Color) {
    if let Some(cell) = buf.cell_mut((x, y))
        && cell.bg != pal().accent
    {
        cell.set_bg(color);
    }
}

fn highlight_cell(buf: &mut Buffer, x: u16, y: u16, color: Color) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        if cell.fg == color {
            cell.modifier.insert(ratatui::style::Modifier::BOLD);
        }

        cell.set_bg(color).set_fg(pal().on_accent);
    }
}

fn picked_cell(buf: &mut Buffer, x: u16, y: u16, bar: Option<u16>, keep_bg: bool, bg: Color) {
    if Some(x) == bar {
        return;
    }

    if let Some(cell) = buf.cell_mut((x, y))
        && (!keep_bg || cell.bg == Color::Reset)
    {
        cell.set_bg(bg);
    }
}

fn dim_cell(buf: &mut Buffer, x: u16, y: u16, palette: &crate::domain::palette::Palette) {
    if let Some(cell) = buf.cell_mut((x, y)) {
        let fg = if cell.fg == Color::Reset { palette.text } else { cell.fg };

        cell.set_fg(tint(fg, palette.base, 0.45));

        if cell.bg != Color::Reset {
            cell.set_bg(tint(cell.bg, palette.base, 0.45));
        }
    }
}

fn read_palette(tty: &mut std::fs::File, colors: &mut [(u8, u8, u8); 16]) {
    let mut got = Vec::new();
    let end = std::time::Instant::now() + std::time::Duration::from_millis(200);
    let fd = tty.as_raw_fd();

    // non-blocking reads in 1 ms steps: poll on /dev/tty answers at once on macOS
    // (POLLNVAL), a blocking read then waits for the next key when 0 reply comes
    // SAFETY: FD is open (TTY lives); F_GETFL / F_SETFL take an int. Its own open file
    // description: stdin keeps its flags.
    unsafe { libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK) };

    // until DA1's `c` reply (`ESC [ ? … c`) or the deadline
    while !da1_seen(&got) && std::time::Instant::now() < end {
        let mut buf = [0u8; 1024];

        match tty.read(&mut buf) {
            Ok(count) if count > 0 => got.extend_from_slice(&buf[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            _ => break,
        }
    }

    let mut defaults = [None; 2];

    for (i, rgb) in parse_osc4(&String::from_utf8_lossy(&got)) {
        match colors.get_mut(i) {
            Some(color) => *color = rgb,
            None => defaults[i - 16] = Some(rgb),
        }
    }

    let _ = crate::domain::palette::DEFAULT_COLORS.set(defaults);
}

fn palette_query() -> String {
    let mut query = String::new();

    for i in 0..16 {
        let _ = write!(query, "\x1b]4;{i};?\x1b\\");
    }

    // the default fg and bg: what a hosted editor asks to pick its dark or light colors
    query.push_str("\x1b]10;?\x1b\\\x1b]11;?\x1b\\");

    query.push_str("\x1b[c");
    query
}

/// Tests: the areas on the accent bg in BUFFER (cells of 1 row in a run, runs of rows next to
/// each other that overlap in x: 1 area). The 1-cursor rule: max. 1 per screen.
#[cfg(test)]
pub(crate) fn cursor_areas(buffer: &Buffer) -> Vec<Rect> {
    let area = buffer.area;
    let runs = (area.top()..area.bottom())
        .flat_map(|y| accent_runs(buffer, y))
        .collect();

    merge_runs(runs)
}

/// Tests: the runs of cells on the accent bg in row Y of BUFFER.
#[cfg(test)]
fn accent_runs(buffer: &Buffer, y: u16) -> Vec<Rect> {
    let accent = pal().accent;
    let area = buffer.area;
    let mut runs = Vec::new();
    let mut start: Option<u16> = None;

    for x in area.left()..=area.right() {
        let on = x < area.right() && buffer[(x, y)].bg == accent;

        match (on, start) {
            (true, None) => start = Some(x),
            (false, Some(from)) => {
                runs.push(Rect::new(from, y, x - from, 1));
                start = None;
            }
            _ => {}
        }
    }

    runs
}

#[cfg(test)]
fn merge_runs(runs: Vec<Rect>) -> Vec<Rect> {
    let mut areas: Vec<Rect> = Vec::new();

    for run in runs {
        let touching = areas
            .iter_mut()
            .find(|area| area.bottom() == run.y && area.left() < run.right() && run.left() < area.right());

        match touching {
            Some(area) => *area = area.union(run),
            None => areas.push(run),
        }
    }

    areas
}
