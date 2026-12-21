use super::{
    BACK, Duration, Line, MIN_H, MIN_W, PANEL_FROM, PANEL_MAX, PANEL_MIN, Paragraph, QUIT, Rect, Span, Style, Terminal,
    VIEW_MAX, theme,
};
use ratatui::crossterm::event::{Event as Ev, KeyCode, KeyEventKind, KeyModifiers};
use std::ops::ControlFlow;

/// The view (inside its frame) and the quest panel (None: too narrow).
pub(super) fn layout(width: u16, height: u16) -> (Rect, Option<Rect>) {
    let pw = if width >= PANEL_FROM {
        (width / 3).clamp(PANEL_MIN, PANEL_MAX)
    } else {
        0
    };

    let room = width.saturating_sub(4 + 2 + if pw > 0 { pw + 2 } else { 0 });
    let vw = room.min(VIEW_MAX);
    let total = vw + 2 + if pw > 0 { pw + 2 } else { 0 };
    let x0 = width.saturating_sub(total) / 2;
    let view = Rect {
        x: x0 + 1,
        y: 4,
        width: vw,
        height: height.saturating_sub(7),
    };
    let side = (pw > 0).then_some(Rect {
        x: x0 + vw + 4,
        y: 3,
        width: pw,
        height: view.height + 2,
    });

    (view, side)
}

/// The terminal's size now.
pub(super) fn size() -> (u16, u16) {
    ratatui::crossterm::terminal::size().unwrap_or((120, 40))
}

/// A blank screen. Not `Terminal::clear`: it asks for the cursor (up to 2 s, keys typed then get lost).
pub(super) fn wipe(top: &mut Terminal<ratatui::backend::CrosstermBackend<crate::ui::frames::Frames>>) {
    let (width, height) = size();
    let _ = top.resize(Rect::new(0, 0, width, height));
}

/// A window under `MIN_W` x `MIN_H` asks for a bigger one. None: go on (big enough, or enter); Some: the exit code.
pub(super) fn size_gate(
    top: &mut Terminal<ratatui::backend::CrosstermBackend<crate::ui::frames::Frames>>,
) -> Option<i32> {
    loop {
        let (width, height) = size();
        if width >= MIN_W && height >= MIN_H {
            return None;
        }

        let _ = top.draw(|frame| {
            let full = frame.area();

            frame.render_widget(ratatui::widgets::Clear, full);
            let lines = vec![
                Line::from(Span::styled("the tutorial needs room", theme::accent_bold())),
                Line::from(""),
                Line::from(vec![
                    Span::styled("this window: ", theme::muted()),
                    Span::styled(format!("{width} × {height}"), theme::fg(theme::pal().caution())),
                    Span::styled(format!(" · best from {MIN_W} × {MIN_H}"), theme::muted()),
                ]),
                Line::from(Span::styled("make the terminal bigger, or full screen.", theme::text())),
                Line::from(Span::styled("it goes on by itself once it fits.", theme::muted())),
                Line::from(""),
                Line::from(vec![
                    Span::styled("enter", theme::bold()),
                    Span::styled(" go on anyway  ", theme::muted()),
                    Span::styled("esc", theme::bold()),
                    Span::styled(" back  ", theme::muted()),
                    Span::styled("ctrl+c", theme::bold()),
                    Span::styled(" quit", theme::muted()),
                ]),
            ];
            let bw = lines
                .iter()
                .map(|line| line.width() as u16)
                .max()
                .unwrap_or(0)
                .min(full.width);
            let bh = (lines.len() as u16).min(full.height);
            let card = Rect {
                x: full.width.saturating_sub(bw) / 2,
                y: full.height.saturating_sub(bh) / 2,
                width: bw,
                height: bh,
            };

            frame.render_widget(Paragraph::new(lines), card);
        });

        // the one stdin reader of the process. Err: a signal or the terminal gone, the tutorial ends
        let Ok(batch) = crate::infra::terminal::read_ready(Duration::from_millis(200)) else {
            return Some(QUIT);
        };
        if let ControlFlow::Break(code) = batch
            .into_iter()
            .try_for_each(|(event, _)| handle_size_event(top, &event))
        {
            return code;
        }
    }
}

fn handle_size_event(
    top: &mut Terminal<ratatui::prelude::CrosstermBackend<crate::ui::frames::Frames>>,
    logged: &ratatui::crossterm::event::Event,
) -> ControlFlow<Option<i32>> {
    match logged {
        Ev::Key(key) if key.kind != KeyEventKind::Release => match key.code {
            KeyCode::Enter => return ControlFlow::Break(None),
            KeyCode::Esc => return ControlFlow::Break(Some(BACK)),
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                return ControlFlow::Break(Some(QUIT));
            }
            _ => {}
        },
        Ev::Resize(..) => {
            wipe(top);
        }
        _ => {}
    }

    ControlFlow::Continue(())
}

/// TEXT wrapped at word ends to WIDTH columns: HEAD before the 1st row, blanks before the rest (`│` repeats).
pub(super) fn wrap(head: &Span<'static>, text: &str, style: Style, width: usize) -> Vec<Line<'static>> {
    use unicode_width::UnicodeWidthStr;
    let hw = head.content.width();

    let rest = if head.content.trim() == "│" {
        head.clone()
    } else {
        Span::raw(" ".repeat(hw))
    };

    let room = width.saturating_sub(hw).max(8);
    let mut rows: Vec<String> = vec![String::new()];

    for word in text.split(' ') {
        append_wrapped_word(room, &mut rows, word);
    }

    rows.into_iter()
        .enumerate()
        .map(|(i, row)| {
            Line::from(vec![
                if i == 0 { head.clone() } else { rest.clone() },
                Span::styled(row, style),
            ])
        })
        .collect()
}

fn append_wrapped_word(room: usize, rows: &mut Vec<String>, word: &str) {
    use unicode_width::UnicodeWidthStr;
    let cur = rows.last_mut().expect("1 row");

    if !cur.is_empty() && cur.width() + 1 + word.width() > room {
        rows.push(word.to_string());
    } else {
        if !cur.is_empty() {
            cur.push(' ');
        }

        cur.push_str(word);
    }
}
