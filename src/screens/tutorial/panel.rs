use super::steps::{Step, TYPE};
use super::{
    Block, Borders, Coach, DOCS, Line, MIN_H, MIN_W, Modifier, Paragraph, Quest, Rect, Span, Style, Task, Wrap, theme,
    wrap,
};

/// The quest panel: the current quest only. The basics done, 0 advanced task yet: the stop offer on top.
pub(super) fn panel_lines(coach: &Coach, width: u16, height: u16) -> Vec<Line<'static>> {
    let width = width as usize;
    let at = coach.quest().unwrap_or(coach.quests.len().saturating_sub(1));
    let ok = Style::default().fg(theme::pal().success());
    let mut lines = Vec::new();

    // the dots: ✓ done quests, ◆ this one, ○ later; a gap between the basics and the advanced
    let mut dots = Vec::new();

    for (i, quest) in coach.quests.iter().enumerate() {
        if i > 0 && quest.advanced && !coach.quests[i - 1].advanced {
            dots.push(Span::styled(" │", theme::muted()));
        }

        let all = quest.tasks.iter().all(|task| coach.is_done(*task));

        dots.push(match (all, i == at) {
            (true, _) => Span::styled(" ✓", ok),
            (false, true) => Span::styled(" ◆", theme::accent_bold()),
            _ => Span::styled(" ○", theme::muted()),
        });
    }

    lines.push(Line::from(dots));
    lines.push(Line::from(""));

    if coach.at_stop() {
        lines.extend(wrap(
            &(Span::styled("✓ ", ok)),
            "basics done: you know enough to work.",
            theme::bold(),
            width,
        ));
        lines.extend(wrap(
            &(Span::raw("  ")),
            "esc esc: stop here, explore the rest on your own.",
            theme::text(),
            width,
        ));
        lines.extend(wrap(
            &(Span::raw("  ")),
            "or go on: the advanced quests.",
            theme::muted(),
            width,
        ));
        lines.push(Line::from(""));
    }

    let Some(quest) = coach.quests.get(at) else {
        return lines;
    };

    let kind = Span::styled(if quest.advanced { "advanced" } else { "basics" }, theme::muted());
    let mut title = Line::from(vec![
        Span::styled(format!("{}/{} ", at + 1, coach.quests.len()), theme::accent_bold()),
        Span::styled(quest.title, theme::bold()),
    ]);

    // each row counted: a title that wraps pushes the docs link off the panel
    if title.width() + 2 + kind.width() <= width {
        title.extend([Span::raw("  "), kind]);
        lines.push(title);
    } else {
        lines.extend([title, Line::from(kind)]);
    }

    lines.push(Line::from(""));

    for task in &quest.tasks {
        lines.extend(task_lines(coach, *task, width));
    }

    append_about(lines, quest, width, height as usize)
}

/// TASK's row; the current one with its steps.
fn task_lines(coach: &Coach, task: Task, width: usize) -> Vec<Line<'static>> {
    let title = coach.title(task);
    if title.is_empty() {
        return Vec::new();
    }

    if coach.is_done(task) {
        return wrap(
            &Span::styled("  ✓ ", Style::default().fg(theme::pal().success())),
            &title,
            theme::muted().add_modifier(Modifier::CROSSED_OUT),
            width,
        );
    }

    if Some(task) != coach.current() {
        return wrap(&Span::styled("  ○ ", theme::muted()), &title, theme::muted(), width);
    }

    let mut lines = wrap(&Span::styled("  › ", theme::accent()), &title, theme::bold(), width);

    if let Some(hint) = coach.hint() {
        let caution = theme::fg(theme::pal().caution());

        lines.extend(wrap(&Span::raw("    "), &hint, caution, width));
    }

    lines.extend(coach.steps().iter().flat_map(|step| step_lines(step, width)));

    lines
}

/// STEP: its key as a pill, then what it does.
fn step_lines(step: &Step, width: usize) -> Vec<Line<'static>> {
    let pill = Span::styled(format!(" {} ", step.keys), theme::pill());
    let indent = Span::raw(" ".repeat(4 + pill.width() + 1));

    let style = if step.keys == TYPE {
        theme::accent_bold()
    } else {
        theme::text()
    };

    let mut lines = wrap(&indent, &step.what, style, width);

    if let Some(first) = lines.first_mut() {
        first.spans.splice(0..1, [Span::raw("    "), pill, Span::raw(" ")]);
    }

    lines
}

/// The concept under the steps, as many paragraphs as fit into HEIGHT rows, then its docs page.
fn append_about(mut lines: Vec<Line<'static>>, quest: &Quest, width: usize, height: usize) -> Vec<Line<'static>> {
    let more = [
        Line::from(""),
        Line::from(vec![
            Span::styled("more: ", theme::muted()),
            Span::styled(format!("{DOCS}{}", quest.doc), theme::accent()),
        ]),
    ];

    lines.push(Line::from(""));

    for paragraph in quest.about {
        let rows = wrap(&Span::styled("│ ", theme::line()), paragraph, theme::text(), width);
        if lines.len() + rows.len() + more.len() > height {
            break;
        }

        lines.extend(rows);
    }

    lines.extend(more);

    lines
}

/// The rows around the view: header, border, the quest panel (or the task on the top row), footer.
pub(super) fn chrome(frame: &mut ratatui::Frame, coach: &Coach, dry: bool, view: Rect, side: Option<Rect>) {
    let geometry = draw_header(frame, dry, view, side);

    draw_quest_panel(frame, coach, side, geometry.border);
    draw_footer(frame, coach.finished(), geometry);
    crate::ui::theme::backdrop(frame.buffer_mut());
}

#[derive(Clone, Copy)]
struct ChromeLayout {
    full: Rect,
    border: Rect,
    x: u16,
    width: u16,
}
fn draw_header(frame: &mut ratatui::Frame, dry: bool, view: Rect, side: Option<Rect>) -> ChromeLayout {
    let full = frame.area();
    let x = view.x.saturating_sub(1);
    let right = side.map_or(view.right() + 1, ratatui::prelude::Rect::right);
    let width = (right - x).min(full.width.saturating_sub(x));
    let mut head = vec![
        Span::styled("codehead", theme::bold()),
        Span::styled("  try it", theme::accent_bold()),
    ];

    if dry {
        head.push(Span::styled("  dry run", theme::muted()));
    }

    // shrunk after the start: a hint, the tutorial goes on
    if full.width < MIN_W || full.height < MIN_H {
        head.push(Span::styled(
            format!(
                "  · small window {} × {}: best from {MIN_W} × {MIN_H}",
                full.width, full.height
            ),
            theme::fg(theme::pal().caution()),
        ));
    }

    frame.render_widget(
        Paragraph::new(Line::from(head)),
        Rect {
            x,
            y: 1,
            width,
            height: 1,
        },
    );
    let border = Rect {
        x,
        y: view.y - 1,
        width: view.width + 2,
        height: view.height + 2,
    };

    frame.render_widget(
        Block::default().borders(Borders::ALL).border_style(theme::line()),
        border,
    );

    ChromeLayout { full, border, x, width }
}

fn draw_quest_panel(frame: &mut ratatui::Frame, coach: &Coach, side: Option<Rect>, border: Rect) {
    let x = border.x;

    if let Some(side_area) = side {
        let block = Block::default()
            .borders(Borders::ALL)
            .border_style(theme::accent())
            .title(Span::styled(" quests ", theme::accent_bold()));
        let inner = block.inner(side_area);

        frame.render_widget(block, side_area);

        // the whole inner area: a shorter list leaves 0 old text
        let width = inner.width.saturating_sub(1);

        frame.render_widget(
            Paragraph::new(panel_lines(coach, width, inner.height)).wrap(Wrap { trim: false }),
            Rect {
                x: inner.x + 1,
                width,
                ..inner
            },
        );
    } else {
        let keys: Vec<&str> = coach.steps().iter().map(|step| step.keys).collect();
        let line = coach
            .current()
            .map_or_default(|task| format!("› {}  [{}]", coach.title(task), keys.join(" · ")));

        frame.render_widget(
            Paragraph::new(Span::styled(
                format!("{line:<width$}", width = border.width as usize),
                theme::accent_bold(),
            )),
            Rect {
                x,
                y: 2,
                width: border.width,
                height: 1,
            },
        );
    }
}

fn draw_footer(frame: &mut ratatui::Frame, finished: bool, geometry: ChromeLayout) {
    let ChromeLayout { full, x, width, .. } = geometry;
    let leave = if finished { "next" } else { "back" };
    let keys = [
        ("F9", "skip step"),
        ("esc esc", leave),
        ("ctrl+enter", "send"),
        ("alt+t", "threads"),
        ("alt+m", "quick"),
        ("F1-F5", "views"),
        ("ctrl+c ctrl+c", "quit"),
    ];
    let mut spans = Vec::new();

    for (i, (key, what)) in keys.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("  "));
        }

        spans.push(Span::styled(*key, theme::bold()));
        spans.push(Span::styled(format!(" {what}"), theme::muted()));
    }

    frame.render_widget(
        Paragraph::new(Line::from(spans)),
        Rect {
            x,
            y: full.height.saturating_sub(2),
            width,
            height: 1,
        },
    );
}
