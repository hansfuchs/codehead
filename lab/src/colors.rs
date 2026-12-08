//! Colors page: the chat with solid message bg (the "chat: solid bubbles" canvas), per theme.
//! Left: a mock chat of 3 agents and the owner; agent bg = agent color into base at `mix`, owner
//! bg = `owner`. Right: the 23 agent colors on base at 4 %, 6 % and 8 %. `gigas`: GIGAS's color.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::glyph::{Cell, Rgb, mix};
use super::put;

pub struct Theme {
    pub name: &'static str,
    base: Rgb,
    surface0: Rgb,
    surface1: Rgb,
    subtext: Rgb,
    text: Rgb,
    accent: Rgb,
}

pub const THEMES: [Theme; 4] = [
    Theme { name: "ember", base: (18, 7, 0), surface0: (36, 19, 10), surface1: (54, 32, 20), subtext: (176, 156, 138), text: (236, 224, 210), accent: (204, 92, 16) },
    Theme { name: "lavender", base: (29, 26, 40), surface0: (43, 39, 57), surface1: (58, 53, 80), subtext: (173, 167, 198), text: (232, 228, 246), accent: (184, 166, 255) },
    Theme { name: "coral", base: (24, 22, 26), surface0: (46, 44, 52), surface1: (66, 63, 74), subtext: (146, 142, 156), text: (232, 230, 236), accent: (255, 117, 101) },
    Theme { name: "amber", base: (21, 7, 0), surface0: (42, 22, 12), surface1: (61, 36, 22), subtext: (168, 146, 124), text: (227, 210, 190), accent: (236, 143, 26) },
];

/// Agent color into base, in %.
pub const MIXES: [u8; 9] = [2, 4, 6, 8, 10, 15, 20, 30, 40];

pub const OWNERS: [&str; 4] = ["surface1", "surface0", "accent 22%", "section"];

pub const TEXTS: [&str; 2] = ["plain", "tinted"];

pub const PALETTE: [(&str, Rgb); 23] = [
    ("lavender", (184, 166, 255)),
    ("lilac", (214, 172, 240)),
    ("periwinkle", (152, 172, 246)),
    ("sky", (128, 190, 238)),
    ("glacier", (160, 208, 240)),
    ("ice", (176, 222, 230)),
    ("aqua", (126, 212, 206)),
    ("teal", (100, 186, 176)),
    ("mint", (164, 228, 194)),
    ("jade", (118, 202, 152)),
    ("sage", (162, 196, 148)),
    ("fern", (138, 184, 112)),
    ("moss", (182, 202, 124)),
    ("lime", (206, 228, 146)),
    ("sand", (228, 204, 170)),
    ("apricot", (246, 182, 134)),
    ("peach", (250, 166, 144)),
    ("coral", (244, 140, 134)),
    ("raspberry", (234, 120, 158)),
    ("rose", (242, 160, 188)),
    ("blush", (248, 194, 210)),
    ("orchid", (230, 150, 214)),
    ("slate", (152, 164, 190)),
];

/// The page's filter values: indexes into THEMES, MIXES, OWNERS, TEXTS, PALETTE.
pub struct Picks {
    pub theme: usize,
    pub mix: usize,
    pub owner: usize,
    pub text: usize,
    pub gigas: usize,
}

impl Default for Picks {
    fn default() -> Picks {
        Picks { theme: 0, mix: 2, owner: 0, text: 0, gigas: 0 }
    }
}

/// 1 message of the mock chat.
enum Message {
    Owner(&'static str, &'static str),
    /// Agent, harness, color (None: GIGAS's pick), time, lines, busy.
    Agent(&'static str, &'static str, Option<usize>, &'static str, &'static [&'static str], bool),
}

const SCRIPT: [Message; 7] = [
    Message::Owner("09:12", "merge tab: show PR checks inline, not in a pane below the list"),
    Message::Owner("09:12", "keep the pane for the selected PR"),
    Message::Agent(
        "GIGAS",
        "claude/opus",
        None,
        "09:12",
        &[
            "read the merge tab. checks pane: drawn below list, 6 rows fixed.",
            "plan: 1 status cell per PR row, pane stays for the selection.",
            "",
            "▸ read src/screens/merge/thread_tab.rs",
            "▸ grep checks_pane src/screens/merge",
            "",
            "status cell: 3 cols, ✓ ✗ ● in green, red, peach.",
            "",
            "@ 09:14",
            "",
            "inline cells drawn. pane kept for the selected PR.",
            "12 tests pass, 0 fail.",
        ],
        false,
    ),
    Message::Agent("NOVA", "codex/gpt-5", Some(7), "09:15", &["checks fetch: gh pr checks per row → 40 calls on open.", "batch via graphql: 1 call."], false),
    Message::Owner("09:16", "batch it"),
    Message::Agent("KITE", "claude/sonnet", Some(19), "09:17", &["▸ just perf", "", "perf: draw 2.1 ms → 2.4 ms with inline cells. budget 20 ms. pass."], false),
    Message::Agent("GIGAS", "claude/opus", None, "09:18", &["graphql batch: 1 call per refresh."], true),
];

/// The chat stream's width (codehead's stream at 100 cols).
const STREAM: u16 = 100;

fn text(buf: &mut Buffer, x: u16, y: u16, line: &str, fg: Rgb, bg: Rgb, right: u16) {
    for (i, ch) in line.chars().enumerate() {
        let at = x + i as u16;

        if at >= right {
            return;
        }

        put(buf, at, y, Cell { ch, fg, bg: Some(bg) });
    }
}

fn fill(buf: &mut Buffer, x: u16, y: u16, width: u16, bg: Rgb) {
    for at in x..x + width {
        put(buf, at, y, Cell { ch: ' ', fg: bg, bg: Some(bg) });
    }
}

pub struct Colors<'a> {
    pub picks: &'a Picks,
}

impl Colors<'_> {
    fn theme(&self) -> &'static Theme {
        &THEMES[self.picks.theme]
    }

    fn owner_bg(&self) -> Rgb {
        let theme = self.theme();

        match self.picks.owner {
            1 => theme.surface0,
            2 => mix(theme.base, theme.accent, 0.22),
            3 => mix(theme.base, theme.surface0, 0.5),
            _ => theme.surface1,
        }
    }

    pub fn draw(&self, buf: &mut Buffer, area: Rect) {
        let stream = STREAM.min(area.width.saturating_sub(40));

        self.chat(buf, Rect { width: stream, ..area });
        self.swatches(buf, Rect { x: area.x + stream + 4, width: area.width.saturating_sub(stream + 4), ..area });
    }

    /// The stream: base bg, 2 cols padding, 1 blank row between messages.
    fn chat(&self, buf: &mut Buffer, area: Rect) {
        let theme = self.theme();
        let bottom = area.bottom();

        for y in area.top()..bottom {
            fill(buf, area.x, y, area.width, theme.base);
        }

        let (left, width) = (area.x + 2, area.width.saturating_sub(4));
        let mut y = area.y + 1;

        for message in &SCRIPT {
            let rows = match message {
                Message::Owner(time, line) => self.owner(*time, line),
                Message::Agent(name, harness, color, time, lines, busy) => {
                    let color = color.map_or(PALETTE[self.picks.gigas].1, |i| PALETTE[i].1);

                    self.agent((name, harness, color), time, lines, *busy, width)
                }
            };

            for (bg, offset, spans) in rows {
                if y >= bottom {
                    return;
                }

                let box_width = offset.map_or(width, |inner| inner + 4);
                let x = left + width.saturating_sub(box_width);

                fill(buf, x, y, box_width, bg);

                for (at, span, fg) in spans {
                    text(buf, x + 2 + at, y, &span, fg, bg, x + box_width - 2);
                }

                y += 1;
            }

            y += 1;
        }
    }

    /// The owner's box: right-aligned, as wide as its text + 4 (min 12 + 4), time on top.
    fn owner(&self, time: &str, line: &str) -> Vec<Row> {
        let theme = self.theme();
        let bg = self.owner_bg();
        let inner = (line.chars().count() as u16).max(12);
        let time_at = inner - time.len() as u16;

        vec![
            (bg, Some(inner), vec![(time_at, time.to_string(), theme.subtext)]),
            (bg, Some(inner), vec![(0, line.to_string(), theme.text)]),
            (bg, Some(inner), vec![]),
        ]
    }

    /// An agent's box: full width, time on top, name + harness at the end, 1 blank row after.
    fn agent(&self, who: (&str, &str, Rgb), time: &str, lines: &[&str], busy: bool, width: u16) -> Vec<Row> {
        let (name, harness, color) = who;
        let theme = self.theme();
        let bg = mix(theme.base, color, f32::from(MIXES[self.picks.mix]) / 100.0);
        let body = if self.picks.text == 1 { mix(theme.text, color, 0.3) } else { theme.text };
        let inner = width.saturating_sub(4);
        let mut rows = vec![(bg, None, vec![(inner - time.len() as u16, time.to_string(), theme.subtext)])];

        for line in lines {
            let spans = if let Some(stamp) = line.strip_prefix("@ ") {
                let dash = (inner as usize).saturating_sub(stamp.len() + 2);

                vec![(0, "─".repeat(dash), mix(bg, color, 0.18)), (dash as u16 + 2, stamp.to_string(), theme.subtext)]
            } else if line.starts_with('▸') {
                vec![(0, line.to_string(), mix(bg, theme.subtext, 0.85))]
            } else {
                vec![(0, line.to_string(), body)]
            };

            rows.push((bg, None, spans));
        }

        let name_len = name.chars().count() as u16;
        let mut head = vec![(0, name.to_string(), color), (name_len + 2, harness.to_string(), theme.subtext)];

        if busy {
            head.push((name_len + harness.len() as u16 + 4, "⠹ at work".to_string(), color));
        }

        rows.push((bg, None, vec![]));
        rows.push((bg, None, head));
        rows.push((bg, None, vec![]));
        rows
    }

    /// The 23 colors: name in its color, then ` Aa ` on base at 4 %, 6 %, 8 %; ▸ marks GIGAS's.
    fn swatches(&self, buf: &mut Buffer, area: Rect) {
        let theme = self.theme();
        let right = area.right();

        text(buf, area.x, area.y, "23 agent colors on base · 4% · 6% · 8%", theme.subtext, theme.base, right);

        for (i, (name, color)) in PALETTE.iter().enumerate() {
            let y = area.y + 2 + i as u16;

            if y >= area.bottom() {
                return;
            }

            let mark = if i == self.picks.gigas { "▸ " } else { "  " };

            text(buf, area.x, y, mark, theme.accent, theme.base, right);
            text(buf, area.x + 2, y, name, *color, theme.base, right);

            for (column, amount) in [0.04, 0.06, 0.08].into_iter().enumerate() {
                let x = area.x + 14 + column as u16 * 7;

                text(buf, x, y, "  Aa  ", theme.text, mix(theme.base, *color, amount), right);
            }
        }
    }
}

/// A row of a box: its bg, its inner width (None: the full stream), its spans (col, text, fg).
type Row = (Rgb, Option<u16>, Vec<(u16, String, Rgb)>);
