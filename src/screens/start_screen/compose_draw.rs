use super::task_layout::TaskLayout;
use super::{
    Agent, App, Field, Frame, Line, Modifier, Paragraph, Rect, Span, Style, UnicodeWidthStr, agents, theme, tilde,
};
use std::fmt::Write as _;

impl App {
    pub(super) fn draw_compose(&mut self, frame: &mut Frame, area: Rect) {
        let label = |text: &str, focused: bool| field_label(text, focused);

        self.sync_task_space();

        if self.draw_space_form(frame, area) {
            return;
        }

        let area = self.compose.sidebar.split(area);

        if !self.compose.sidebar.shown() && self.compose.field == Field::Devices {
            self.compose.field = Field::Agents;
        }

        self.draw_task_sidebar(frame);
        let wide = super::compose_files::split_task(area);
        let form = wide.map_or(area, |(task, _)| task);

        let layout = self.task_layout(form);

        draw_task_drafts(self, frame, layout.r_drafts);

        if let Some((_, side)) = wide {
            self.preview.regions.attachments_area = side;
            self.draw_compose_side(frame, side);
        } else if self.compose.attachments.is_some() {
            let files = Rect {
                y: layout.r_drafts.bottom(),
                height: area.bottom().saturating_sub(layout.r_drafts.bottom()),
                ..area
            };

            self.preview.regions.attachments_area = files;
            self.draw_compose_files(frame, files);
            return;
        }

        draw_task_title(self, frame, label, layout.l_title, layout.i_title);

        draw_task_repository(self, frame, label, &layout);

        draw_task_agents(self, frame, label, layout.l_agents, layout.r_agents);
        draw_task_notes(self, frame, label, layout.n_notes, layout.l_notes, layout.notes);
        draw_task_prompt(self, frame, label, layout.l_prompt, layout.i_prompt);
        self.draw_task_start(frame, layout.start);

        if layout.below > 0 {
            let more = Line::styled("↓ more: tab ", theme::muted()).right_aligned();

            frame.render_widget(
                more,
                Rect {
                    height: 1,
                    ..layout.start
                },
            );
        }

        // the fields on the section bg, below their label bands (as in the thread view)
        for rect in [
            layout.repo_row,
            layout.space_row,
            layout.info,
            layout.opts,
            layout.issue_row,
            layout.access_row,
        ] {
            theme::fill(frame.buffer_mut(), rect, theme::section());
        }
    }

    /// Text rows of an agent card: name, harness · model, effort.
    pub(super) fn card_text(&self, agent: &Agent) -> [String; 3] {
        let tech = crate::ui::cards::tech(agent);
        let effort = crate::ui::cards::effort(agent, &self.agent_list.effort);

        [agent.name.clone(), tech, effort]
    }

    /// Agent card: sprite left, text right, 0 lines. Picked: the card on a tint of the agent
    /// color, the order right of the name (2+ picks). Cursor: the name on the accent pill.
    pub(super) fn draw_card(&self, frame: &mut Frame, area: Rect, agent: &Agent, cur: bool) {
        let color = agents::color(agent.color.as_deref());
        let order = self.compose.picks.iter().position(|pick| *pick == agent.name);

        let title = match order {
            Some(index) if self.compose.picks.len() > 1 => Some(Span::styled(
                format!(" {} ", index + 1),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            )),
            _ => None,
        };

        let look = crate::ui::cards::Look {
            cur,
            lit: order.is_some(),
            pad: true,
            state: crate::domain::avatar::Status::Idle,
            title,
        };

        crate::ui::cards::draw(frame, area, agent, &self.task_card_text(agent), look);
    }

    /// New-thread card rows: name, harness · model, effort, the agent's sequence.
    pub(super) fn task_card_text(&self, agent: &Agent) -> [String; 4] {
        let [name, tech, effort] = self.card_text(agent);
        let (slug, start) = self.sequence_of(&agent.name);

        let sequence = match self
            .sequence_selection
            .sequence_lib
            .sequence(&slug)
            .filter(|_| !slug.is_empty())
        {
            Some(sequence) if start > 0 => format!("◆ {} › {}", sequence.name, start + 1),
            Some(sequence) => format!("◆ {}", sequence.name),
            None => "no sequence".into(),
        };

        [name, tech, effort, sequence]
    }
}

/// A section's label: 1 band on the panel bg (the focused field's: accent), as in the thread view.
fn field_label(text: &str, focused: bool) -> Paragraph<'static> {
    Paragraph::new(Line::styled(
        format!(" {text}"),
        if focused { theme::accent_bold() } else { theme::muted() },
    ))
    .style(theme::panel())
}

/// A button: the accent pill with the keys on it, else bold text with 0 bg (a bg would read as
/// picked, as a field's does).
fn draft_button_style(cur: bool) -> Style {
    if cur {
        theme::pill().add_modifier(Modifier::BOLD)
    } else {
        theme::bold()
    }
}

/// An input's bg: the section bg under the panel bands of the labels.
fn input_bg() -> Style {
    Style::default().bg(theme::section()).fg(theme::pal().text)
}

fn push_carry_line(lines: &mut Vec<Line<'_>>, session: &crate::infra::claude::Session) {
    lines.push(Line::from(vec![
        Span::styled(
            if session.thread.is_some() {
                "  ↳ thread "
            } else {
                "  ↳ claude code "
            },
            theme::accent(),
        ),
        Span::raw(session.title.clone()),
        Span::styled(
            format!(
                " · last response, {}",
                crate::domain::naming::counted(session.last.lines().count(), "line")
            ),
            theme::muted(),
        ),
    ]));
}

/// The drafts row's files button at X: the task's attachments (open: lit, a click closes).
fn draw_files_button(app: &mut App, frame: &mut Frame<'_>, r_drafts: Rect, x: u16, cur: bool) -> Rect {
    let text = format!(" files ({}) ", app.compose.files.len());
    let area = Rect {
        x: x.min(r_drafts.right()),
        width: (text.width() as u16).min(r_drafts.right().saturating_sub(x)),
        ..r_drafts
    };
    let open = app.compose.attachments.is_some();

    frame.render_widget(Paragraph::new(text).style(draft_button_style(cur || open)), area);
    app.preview.regions.files_button = area;

    area
}

fn draw_task_drafts_hint(frame: &mut Frame<'_>, r_drafts: Rect, btn: usize, save_area: Rect) {
    let hint = match btn {
        0 => "enter: list of unsent tasks",
        1 => "enter: keep the task for later, start over",
        _ => "enter: the task's attachments, with previews",
    };

    let hx = save_area.right() + 2;
    let hint_area = Rect {
        x: hx,
        width: r_drafts.right().saturating_sub(hx),
        ..r_drafts
    };

    if hint.width() <= usize::from(hint_area.width) {
        frame.render_widget(Paragraph::new(Line::styled(hint, theme::muted())), hint_area);
    }
}

pub(super) fn draw_chip_row(
    chip: Style,
    frame: &mut Frame<'_>,
    row_area: Rect,
    name: &str,
    on: bool,
    value: &str,
    text: String,
) -> Rect {
    // 0 name (a section of 1 row): the chip's text in the column of the labels
    let head = if name.is_empty() {
        String::new()
    } else {
        format!(" {name:<7}")
    };

    let x = row_area.x + head.width() as u16;
    let value = format!(" {value} ");
    let area = Rect {
        x: x.min(row_area.right().saturating_sub(1)),
        y: row_area.y,
        width: (value.width() as u16).min(row_area.right().saturating_sub(x)),
        height: row_area.height,
    };
    let spans = vec![
        Span::styled(head, if on { theme::accent_bold() } else { theme::muted() }),
        Span::styled(value, if on { chip.bg(theme::pal().surface0) } else { chip }),
        Span::styled(if on { "▾" } else { " " }, theme::accent()),
        Span::raw("  "),
        Span::styled(text, theme::muted()),
    ];

    let spans = crate::ui::text_wrap::cut_spans(spans, usize::from(row_area.width));

    frame.render_widget(Paragraph::new(Line::from(spans)), row_area);

    area
}

fn draw_task_drafts(app: &mut App, frame: &mut Frame<'_>, r_drafts: Rect) {
    let on = app.compose.field == Field::Drafts;
    let btn = app.draft_btn();
    let state = |cur: bool| draft_button_style(cur);
    let mut x = r_drafts.x;

    app.preview.regions.drafts = Rect::default();

    if !app.draft_selection.drafts.is_empty() {
        let text = format!(" view drafts ({}) ", app.draft_selection.drafts.len());
        let view_area = Rect {
            x,
            width: (text.width() as u16).min(r_drafts.width),
            ..r_drafts
        };

        frame.render_widget(Paragraph::new(text).style(state(on && btn == 0)), view_area);
        app.preview.regions.drafts = view_area;
        x = view_area.right() + 2;
    }

    let text = " save as draft ";
    let save_area = Rect {
        x,
        width: (text.width() as u16).min(r_drafts.right().saturating_sub(x)),
        ..r_drafts
    };

    frame.render_widget(Paragraph::new(text).style(state(on && btn == 1)), save_area);
    app.preview.regions.save_draft = save_area;
    let files_area = draw_files_button(app, frame, r_drafts, save_area.right() + 2, on && btn == 2);

    if on && app.draft_selection.drafts_menu.is_none() {
        draw_task_drafts_hint(frame, r_drafts, btn, files_area);
    }
}

fn draw_task_title(
    app: &mut App,
    frame: &mut Frame<'_>,
    label: impl Fn(&str, bool) -> Paragraph<'static>,
    l_title: Rect,
    i_title: Rect,
) {
    if i_title.height == 0 {
        return;
    }

    frame.render_widget(
        label(
            if app.compose.title.is_empty() {
                "title · optional: the prompt's 1st line"
            } else {
                "title"
            },
            app.compose.field == Field::Title,
        ),
        l_title,
    );
    frame.render_widget(Paragraph::new("").style(input_bg()), i_title);
    app.compose.title.style = Some(input_bg());
    app.compose.title.render(
        frame,
        Rect {
            x: i_title.x + 1,
            width: i_title.width.saturating_sub(2),
            ..i_title
        },
        app.compose.field == Field::Title,
    );
}

fn draw_task_repository(
    app: &mut App,
    frame: &mut Frame<'_>,
    label: impl Fn(&str, bool) -> Paragraph<'static>,
    layout: &TaskLayout,
) {
    let TaskLayout {
        l_where,
        repo_row,
        l_issue,
        issue_row,
        l_access,
        access_row,
        info,
        opts,
        ..
    } = *layout;

    let field = app.compose.field;

    frame.render_widget(
        label(
            "works in",
            matches!(field, Field::Repo | Field::Space | Field::Where | Field::Opts),
        ),
        l_where,
    );
    let chip = Style::default().fg(theme::pal().text).add_modifier(Modifier::BOLD);

    // a row: the sub-label, the chip (its area back), the text
    let row = |frame: &mut Frame, row_area: Rect, name: &str, on: bool, value: String, text: String| -> Rect {
        draw_chip_row(chip, frame, row_area, name, on, &value, text)
    };

    let (repo_name, repo_text) = match &app.repository.repo {
        Some(repo) if app.clone_first().is_some() => {
            (repo.name.clone(), format!("{} · 0 clone yet", tilde(&repo.path)))
        }
        Some(repo) => (repo.name.clone(), tilde(&repo.path)),
        None => (
            "0 git repo".into(),
            format!("works in {} · enter: pick a repo", tilde(crate::infra::config::home())),
        ),
    };

    app.preview.regions.repo_chip = row(
        frame,
        repo_row,
        "repo",
        app.compose.field == Field::Repo,
        repo_name,
        repo_text.clone(),
    );
    app.preview.regions.repo_row = repo_row;
    draw_space_chip(app, frame, repo_row, &repo_text);
    app.draw_space_row(frame, layout.space_row, " space  ");

    draw_task_branch(app, frame, issue_row, info, row);

    if app.issue_row_shown() && issue_row.height > 0 {
        frame.render_widget(label("issue", field == Field::Issue), l_issue);
    }

    if access_row.height > 0 {
        frame.render_widget(label("access", field == Field::Access), l_access);
        app.draw_task_access(frame, access_row, chip);
    }

    // opts: ◼ checkout, ◻ stash below it, in the column of the sub-labels
    draw_task_options(app, frame, opts);
}

fn draw_task_branch(
    app: &mut App,
    frame: &mut Frame<'_>,
    issue_row: Rect,
    info: Rect,
    row: impl Fn(&mut Frame<'_>, Rect, &str, bool, String, String) -> Rect,
) {
    if app.issue_row_shown() && issue_row.height > 0 {
        draw_task_issue(app, frame, issue_row, &row);
    }

    if !app.repository.wheres.is_empty() {
        app.preview.regions.where_chip = row(
            frame,
            info,
            "branch",
            app.compose.field == Field::Where,
            app.where_chip(),
            app.where_text(),
        );
        app.preview.regions.where_row = info;
    }
}

fn draw_task_issue(
    app: &mut App,
    frame: &mut Frame<'_>,
    issue_row: Rect,
    row: &impl Fn(&mut Frame<'_>, Rect, &str, bool, String, String) -> Rect,
) {
    let on = app.compose.field == Field::Issue;
    let (value, text) = app.issue_chip_text();

    app.preview.regions.issue_chip = row(frame, issue_row, "", on, value, text);
    app.preview.regions.issue_row = issue_row;
}

fn draw_task_options(app: &mut App, frame: &mut Frame<'_>, opts: Rect) {
    if opts.height > 0 {
        draw_task_option_boxes(app, frame, opts);
    }
}

fn draw_task_option_boxes(app: &mut App, frame: &mut Frame<'_>, opts: Rect) {
    let on = app.compose.field == Field::Opts;
    let x = opts.x;

    for (i, (checked, enabled), label) in [
        (0, app.checkout_box(), "checkout selected branch"),
        (1, app.stash_box(), "stash conflicting local changes (git stash)"),
    ] {
        if i as u16 >= opts.height {
            break;
        }

        let text = format!(" {} {label} ", if checked { "◼" } else { "◻" });
        let width = (text.width() as u16).min((opts.x + opts.width).saturating_sub(x));

        // the box under the cursor: accent, like the other fields (disabled: dim on accent)
        let style = match (enabled, on && app.repository.opt_i == i) {
            (true, true) => theme::pill().add_modifier(Modifier::BOLD),
            (false, true) => theme::pill().add_modifier(Modifier::DIM),
            (false, false) => Style::default().fg(theme::pal().overlay0),
            (true, false) if checked => Style::default().fg(theme::pal().text),
            (true, false) => theme::muted(),
        };

        let area = Rect {
            x,
            y: opts.y + i as u16,
            width,
            height: 1,
        };

        frame.render_widget(Paragraph::new(text).style(style), area);
        app.preview.regions.opts.push((area, i));
    }
}

fn draw_task_agents(
    app: &mut App,
    frame: &mut Frame<'_>,
    label: impl Fn(&str, bool) -> Paragraph<'static>,
    l_agents: Rect,
    r_agents: Rect,
) {
    // a wide screen: the agents in the sidebar
    if app.compose.sidebar.shown() {
        app.preview.regions.task_agents = Rect::default();
        return;
    }

    let focused = app.compose.field == Field::Agents;

    let mut agents_label = match app.compose.picks.len() {
        0 => "agents · 0 picked".to_string(),
        1 => "agents · 1 picked".to_string(),
        count => format!("agents · {count} picked: 1st starts the thread, the others join"),
    };

    if focused {
        agents_label.push_str(" · ctrl+.: new agent");
    }

    frame.render_widget(label(&agents_label, focused), l_agents);
    app.preview.regions.task_agents = r_agents;
    app.draw_agent_grid(frame, r_agents, true);
}

fn draw_task_notes(
    app: &mut App,
    frame: &mut Frame<'_>,
    label: impl Fn(&str, bool) -> Paragraph<'static>,
    n_notes: usize,
    l_notes: Rect,
    notes: Rect,
) {
    if l_notes.height == 0 {
        app.preview.regions.notes_label = Rect::default();
        return;
    }

    let focused = app.compose.field == Field::Notes;

    let mut notes_label = if n_notes == 0 {
        "notes · 0 picked".to_string()
    } else {
        format!("notes · {n_notes} picked, listed above the prompt")
    };

    if !app.compose.carry.is_empty() {
        let _ = write!(
            notes_label,
            " · {} context (threads sidebar: c)",
            app.compose.carry.len()
        );
    }

    if focused {
        notes_label.push_str(" · enter: pick · ⌫: drop all");
    }

    frame.render_widget(label(&notes_label, focused), l_notes);
    app.preview.regions.notes_label = l_notes;
    let mut lines: Vec<Line> = app
        .note_list
        .selected
        .iter()
        .take(5)
        .map(|note| Line::from(vec![Span::styled("  ◼ ", theme::accent()), Span::raw(note.clone())]))
        .collect();

    if n_notes > 5 {
        lines.push(Line::styled(format!("  … {} more", n_notes - 5), theme::muted()));
    }

    for session in app.compose.carry.iter().take(5) {
        push_carry_line(&mut lines, session);
    }

    frame.render_widget(Paragraph::new(lines), notes);
}

fn draw_task_prompt(
    app: &mut App,
    frame: &mut Frame<'_>,
    label: impl Fn(&str, bool) -> Paragraph<'static>,
    l_prompt: Rect,
    i_prompt: Rect,
) {
    let text = if app.compose.simple {
        "what should the agent do?"
    } else {
        "prompt"
    };

    frame.render_widget(label(text, app.compose.field == Field::Prompt), l_prompt);
    frame.render_widget(Paragraph::new("").style(input_bg()), i_prompt);
    let inner = app.draw_place(frame, i_prompt.inner(ratatui::layout::Margin::new(1, 0)));

    app.compose.prompt.marks = app.agent_names();
    app.compose.prompt.style = Some(input_bg());
    app.compose
        .prompt
        .render(frame, inner, app.compose.field == Field::Prompt);
}

/// The repo's space at the end of the repo row (TEXT: the row's text after the chip); a long
/// text: the chip over its end.
fn draw_space_chip(app: &App, frame: &mut Frame<'_>, repo_row: Rect, text: &str) {
    let chip = Line::from(app.space_chip());
    let width = chip.width() as u16;
    let x =
        (app.preview.regions.repo_chip.right() + 3 + text.width() as u16).min(repo_row.right().saturating_sub(width));
    if width == 0 || x < repo_row.x {
        return;
    }

    let area = Rect { x, width, ..repo_row };

    frame.render_widget(Paragraph::new(chip), area);
}
