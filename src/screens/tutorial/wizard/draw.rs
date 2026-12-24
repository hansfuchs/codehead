use super::{COL, Frame, Line, Paragraph, Rect, SCREENS, Screen, Span, Wizard, theme};

const PICKER_COL: u16 = 84;

impl Wizard {
    pub(super) fn draw(&self, frame: &mut Frame) {
        let full = frame.area();

        frame.render_widget(ratatui::widgets::Clear, full);
        let col = column(full, COL);
        let Rect { x, width, .. } = col;
        let mut lines: Vec<Line> = Vec::new();

        lines.push(self.header(width));
        lines.push(Line::from(""));
        lines.push(Line::from(""));
        let (title, concept) = self.title();

        // tests read the screen, motion off: 0 decode
        let reveal = if cfg!(test) || !crate::domain::motion::on() {
            1.0
        } else {
            (self.entered.elapsed().as_secs_f32() / 0.45).min(1.0)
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

        draw_screen_content(self, frame, full, width, x, col, lines);
    }

    /// The open avatar picker, over the wizard's column.
    pub(super) fn draw_picker(&mut self, frame: &mut Frame) {
        let color = crate::domain::agents::color(Some(self.crew_state.crew[self.crew_state.focus].color));

        if let Some(picker) = self.crew_state.picker.as_mut() {
            let full = frame.area();

            // the wizard's column cuts the picker's row of keys
            picker.render(frame, column(full, PICKER_COL), color);
        }
    }
}

/// The middle WIDTH columns of FULL.
fn column(full: Rect, width: u16) -> Rect {
    let width = width.min(full.width.saturating_sub(4));

    Rect {
        x: full.x + (full.width.saturating_sub(width)) / 2,
        y: full.y + 1,
        width,
        height: full.height.saturating_sub(2),
    }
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

/// SPANS as the cursor line of a list: `draw_screen_content` puts the focus row's bg under the whole row.
pub(super) fn focus_line(spans: Vec<Span<'static>>) -> Line<'static> {
    Line::from(spans).style(ratatui::style::Style::default().bg(theme::pal().surface1))
}

/// The rows of COL that LINES draws as cursor lines (`focus_line`) get the focus bg over the whole row.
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
