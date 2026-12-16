use super::{COL, Frame, Line, Paragraph, Rect, SCREENS, Screen, Span, Wizard, theme};

impl Wizard {
    pub(super) fn draw(&self, frame: &mut Frame) {
        draw_wizard(self, frame);
    }
}

fn draw_wizard(wizard: &Wizard, frame: &mut Frame) {
    let full = frame.area();

    frame.render_widget(ratatui::widgets::Clear, full);
    let width = COL.min(full.width.saturating_sub(4));
    let x = full.x + (full.width.saturating_sub(width)) / 2;
    let height = full.height.saturating_sub(2);
    let col = Rect {
        x,
        y: full.y + 1,
        width,
        height,
    };
    let mut lines: Vec<Line> = Vec::new();

    lines.push(wizard.header(width));
    lines.push(Line::from(""));
    lines.push(Line::from(""));
    let (title, concept) = wizard.title();

    // tests read the screen, motion off: 0 decode
    let reveal = if cfg!(test) || !crate::domain::motion::on() {
        1.0
    } else {
        (wizard.entered.elapsed().as_secs_f32() / 0.45).min(1.0)
    };

    lines.push(Line::from(crate::ui::avatar::decode(
        vec![Span::styled(format!("  {title}"), theme::accent_bold())],
        reveal,
        theme::accent(),
        theme::muted(),
    )));
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(format!("  {concept}"), theme::text())));
    lines.push(Line::from(""));

    draw_screen_content(wizard, frame, full, width, x, col, lines);
}

fn draw_screen_content(
    wizard: &Wizard,
    frame: &mut Frame<'_>,
    full: Rect,
    width: u16,
    x: u16,
    col: Rect,
    mut lines: Vec<Line<'static>>,
) {
    match SCREENS[wizard.screen] {
        Screen::Harness => wizard.draw_harness(&mut lines),
        Screen::Tools => super::tools::draw_tools(wizard, &mut lines),
        Screen::Home => wizard.draw_home(&mut lines),
        Screen::Spaces => super::spaces::draw_spaces(wizard, &mut lines),
        Screen::Crew => wizard.draw_crew(&mut lines),
        Screen::Try => wizard.draw_try(&mut lines, width),
        Screen::Next => wizard.draw_next(&mut lines),
    }

    mark_focus_lines(frame, col, &lines);
    frame.render_widget(Paragraph::new(lines), col);

    // footer: the keys (esc 1st: never cut), the note on its own row above
    let foot = Rect {
        x,
        y: full.y + full.height.saturating_sub(2),
        width,
        height: 1,
    };
    let mut spans = Vec::new();

    for (i, (key, what)) in wizard.keys().into_iter().enumerate() {
        if i > 0 {
            spans.push(Span::styled("  ", theme::muted()));
        }

        spans.push(Span::styled(key, theme::bold()));
        spans.push(Span::styled(format!(" {what}"), theme::muted()));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), foot);

    if !wizard.harness_state.note.is_empty() && foot.y > col.y {
        let row = Rect { y: foot.y - 1, ..foot };

        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("· {}", wizard.harness_state.note),
                theme::fg(theme::pal().caution()),
            )),
            row,
        );
    }
}

/// SPANS as the cursor line of a list: `draw_screen_content` puts the focus row's bg under the
/// whole row.
pub(super) fn focus_line(spans: Vec<Span<'static>>) -> Line<'static> {
    Line::from(spans).style(ratatui::style::Style::default().bg(theme::pal().surface1))
}

/// The rows of COL that LINES draws as cursor lines (`focus_line`): the focus row's bg over the
/// whole row.
fn mark_focus_lines(frame: &mut Frame, col: Rect, lines: &[Line<'static>]) {
    for (i, line) in lines.iter().enumerate() {
        let Ok(offset) = u16::try_from(i) else {
            return;
        };
        if line.style.bg != Some(theme::pal().surface1) || offset >= col.height {
            continue;
        }

        theme::focus_row(
            frame.buffer_mut(),
            Rect {
                y: col.y + offset,
                height: 1,
                ..col
            },
        );
    }
}
