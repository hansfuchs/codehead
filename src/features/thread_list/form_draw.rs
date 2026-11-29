use super::{
    Block, BorderType, Borders, Clear, Form, Frame, Line, Modifier, Paragraph, Path, Rect, Span, repo_name, theme,
};

impl Form {
    pub(super) fn draw(&mut self, frame: &mut Frame, area: Rect) {
        draw_form(self, frame, area);
    }

    fn draw_project_row(
        &self,
        project_row_frame: ProjectRowFrame<'_, '_, '_>,
        line: impl Fn(&mut Frame<'_>, u16, Line<'_>),
        check: impl Fn(bool, bool, String) -> Vec<Span<'static>>,
        i: usize,
        slug: &str,
        on: bool,
    ) {
        let ProjectRowFrame { frame, y } = project_row_frame;

        let mut spans = vec![Span::raw("  ")];

        spans.extend(check(on, self.row == 2 + i, slug.to_owned()));

        if i == 0 && self.projs.len() == 1 {
            spans.push(Span::styled(
                "  0 projects in this repo: settings → projects",
                theme::muted(),
            ));
        }

        line(frame, *y, Line::from(spans));
        *y += 1;
    }

    fn draw_agent_rows(
        &mut self,
        frame: &mut Frame<'_>,
        mut y: u16,
        line: impl Fn(&mut Frame<'_>, u16, Line<'_>),
        check: impl Fn(bool, bool, String) -> Vec<Span<'static>>,
    ) {
        y += 1;
        let lead = self.agents.iter().position(|agent| agent.1);

        for (i, (name, on)) in self.agents.iter().enumerate() {
            self.draw_agent_row(AgentRowLayout { frame, y: &mut y, lead }, &line, &check, i, name, *on);
        }

        let applied = crate::domain::sandbox_access::effective(&self.access_defaults, &self.access);
        let on = self.row == self.access_row();
        let style = if on { theme::pill() } else { theme::text() };

        line(
            frame,
            y,
            Line::from(vec![
                field_label(on, "access"),
                Span::styled(format!(" {} ", applied.summary()), style),
                Span::styled(
                    format!("  {} · enter: per repo", applied.template().help()),
                    theme::muted(),
                ),
            ]),
        );
        y += 1;

        if let Some(error) = &self.error {
            line(frame, y, Line::styled(error.clone(), theme::fg(theme::pal().error())));
            y += 1;
        }

        y += 1;
        line(
            frame,
            y,
            Line::styled(
                "ctrl+s: save · esc: cancel · live agents leave / join at once",
                theme::muted(),
            ),
        );
    }

    fn draw_agent_row(
        &self,
        context: AgentRowLayout<'_, '_, '_>,
        line: &impl Fn(&mut Frame<'_>, u16, Line<'_>),
        check: &impl Fn(bool, bool, String) -> Vec<Span<'static>>,
        i: usize,
        name: &str,
        on: bool,
    ) {
        let AgentRowLayout { frame, y, lead } = context;

        let mut spans = vec![Span::raw("  ")];

        spans.extend(check(
            on,
            self.row == 2 + self.projs.len() + self.links.len() + i,
            name.to_owned(),
        ));

        if Some(i) == lead {
            spans.push(Span::styled("  lead", theme::muted()));
        }

        line(frame, *y, Line::from(spans));
        *y += 1;
    }
}

fn draw_form_line(inner: Rect, frame: &mut Frame<'_>, y: u16, line: Line<'_>) {
    if y < inner.bottom() {
        frame.render_widget(Paragraph::new(line), Rect { y, height: 1, ..inner });
    }
}

fn field_label(on: bool, name: &str) -> Span<'static> {
    Span::styled(
        format!("{name:<8}"),
        if on { theme::accent_bold() } else { theme::muted() },
    )
}

fn check_spans(on: bool, highlighted: bool, text: String) -> Vec<Span<'static>> {
    let style = if highlighted { theme::pill() } else { theme::text() };

    vec![
        Span::styled(
            if on { "◼ " } else { "◻ " },
            if on { theme::accent() } else { theme::line() },
        ),
        Span::styled(text, style),
    ]
}

fn draw_form(state: &mut Form, frame: &mut Frame, area: Rect) {
    let bounds = form_bounds(state, area);

    let inner = draw_form_frame(frame, bounds);
    let mut y = inner.y;

    let line = |frame: &mut Frame, y: u16, text: Line| {
        draw_form_line(inner, frame, y, text);
    };

    let label = |on: bool, name: &str| field_label(on, name);

    line(frame, y, Line::from(label(state.row == 0, "title")));

    if y < inner.bottom() {
        state.title.render(
            frame,
            Rect {
                x: inner.x + 8,
                y,
                width: inner.width.saturating_sub(8),
                height: 1,
            },
            state.row == 0,
        );
    }

    y += 1;

    let repo = match state.repos.get(state.repo_i).cloned().flatten() {
        Some(path) => format!("{} · {}", repo_name(Path::new(&path)), path),
        None => format!("auto: {} (the repo of its dir)", state.auto),
    };

    let style = if state.row == 1 { theme::pill() } else { theme::text() };

    line(
        frame,
        y,
        Line::from(vec![
            label(state.row == 1, "repo"),
            Span::styled(format!("‹ {repo} ›"), style),
            Span::styled("  ←→", theme::muted()),
        ]),
    );
    y += 1;

    let check = |on: bool, highlighted: bool, text: String| check_spans(on, highlighted, text);

    line(
        frame,
        y,
        Line::styled(
            "projects (space: on / off; auto: the agents pick)",
            theme::muted().add_modifier(Modifier::BOLD),
        ),
    );
    draw_form_rows(state, frame, y, line, check);
}

fn draw_form_rows(
    state: &mut Form,
    frame: &mut Frame<'_>,
    mut y: u16,
    line: impl Fn(&mut Frame<'_>, u16, Line<'_>),
    check: impl Fn(bool, bool, String) -> Vec<Span<'static>>,
) {
    y += 1;

    for (i, (slug, on)) in state.projs.iter().enumerate() {
        state.draw_project_row(ProjectRowFrame { frame, y: &mut y }, &line, &check, i, slug, *on);
    }

    line(
        frame,
        y,
        Line::styled(
            "linked repos (space: keep / drop)",
            theme::muted().add_modifier(Modifier::BOLD),
        ),
    );
    y += 1;

    if state.links.is_empty() {
        line(frame, y, Line::styled("  0 linked repos", theme::muted()));
        y += 1;
    }

    for (i, (dir, on)) in state.links.iter().enumerate() {
        let mut spans = vec![Span::raw("  ")];

        spans.extend(check(*on, state.row == 2 + state.projs.len() + i, dir.clone()));
        line(frame, y, Line::from(spans));
        y += 1;
    }

    line(
        frame,
        y,
        Line::styled(
            "agents (space: on / off; the 1st on: lead)",
            theme::muted().add_modifier(Modifier::BOLD),
        ),
    );
    state.draw_agent_rows(frame, y, line, check);
}

fn form_bounds(state: &Form, area: Rect) -> Rect {
    let width = area.width.saturating_sub(4).min(76);
    let body = 2
        + 1
        + state.projs.len()
        + 1
        + state.links.len().max(1)
        + 1
        + state.agents.len()
        + 1
        + 2
        + usize::from(state.error.is_some());
    let height = (body as u16 + 2).min(area.height);

    Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + 1.min(area.height.saturating_sub(height)),
        width,
        height,
    }
}

fn draw_form_frame(frame: &mut Frame, area: Rect) -> Rect {
    frame.render_widget(Clear, area);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(" edit thread ", theme::accent_bold()))
        .style(theme::text());
    let inner = block.inner(area);

    frame.render_widget(block, area);

    Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    }
}

struct AgentRowLayout<'frame, 'buffer, 'row> {
    frame: &'frame mut Frame<'buffer>,
    y: &'row mut u16,
    lead: Option<usize>,
}

struct ProjectRowFrame<'frame, 'buffer, 'row> {
    frame: &'frame mut Frame<'buffer>,
    y: &'row mut u16,
}
