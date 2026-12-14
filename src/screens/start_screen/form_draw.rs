use super::screen_layout::split_side_by_side;
use super::{
    Agent, App, Constraint, F_BUTTONS, F_COLOR, F_EFFORT, F_HARNESS, F_MCP, F_MODE, F_MODEL, F_NAME, F_PROMPT, F_SET,
    F_SPACE, F_SPRITE, F_STYLE, F_SUBSCRIPTION, F_VOICE, Frame, Layout, Line, Modal, Modifier, Paragraph, Rect, Span,
    Style, THIN, UnicodeWidthStr, Wrap, agents, sprites, theme,
};

impl App {
    /// The new / edit agent screen in the body: the form left, the agent's profile right (the
    /// agents tab's sidebar, live from the form). Narrow: the form alone.
    pub(super) fn draw_agent_screen(&mut self, frame: &mut Frame, body: Rect) {
        let Some(Modal::Agent(form)) = &self.overlays.modal else {
            return;
        };

        let agent = form.agent(&self.agent_list.styles, self.agent_list.global_style.as_deref());

        let form_area = if body.width < THIN {
            body
        } else {
            let (form_area, side, _) = split_side_by_side(body, true);

            draw_profile_sidebar(self, frame, side, &agent);
            form_area
        };

        self.draw_agent_form(frame, form_area);
    }

    fn draw_agent_form(&mut self, frame: &mut Frame, area: Rect) {
        let global = self.agent_list.global_style.as_deref();

        let Some(Modal::Agent(form)) = &mut self.overlays.modal else {
            return;
        };

        let title = if form.edit.is_some() { "edit agent" } else { "new agent" };
        let [head, _, inner] =
            Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Max(40)]).areas(area);

        frame.render_widget(Paragraph::new(Line::styled(title, theme::accent_bold())), head);

        // 0-8 single-line fields (space, subscription: 0 rows when hidden), 9 note, 10 MCP
        // servers, 12 sprite set, 13 sprite, 15-16 voice, 18-19 system prompt, 21 error, 22 buttons
        let rows = Layout::vertical(form_rows(form)).split(inner);

        let lab = |text: &str, on: bool| form_label(text, on);

        // single-line rows: label left, value right
        draw_form_fields(frame, form, &rows, lab);

        draw_form_note(frame, global, form, &rows);

        // MCP servers: codehead's, ←→ pick, space on / off
        draw_form_servers(frame, form, &rows, lab);

        // avatar: the category, then the live avatar; enter opens the picker
        let cat = draw_form_categories(frame, form, &rows, lab);

        draw_form_avatar(frame, form, &rows, lab, cat);

        draw_form_text(frame, form, &rows);

        let buttons = draw_form_buttons(frame, form, &rows);

        self.preview.regions.buttons = buttons;

        // the avatar picker over the form
        if let Some(Modal::Agent(form)) = &mut self.overlays.modal {
            draw_avatar_picker(frame, inner, form);
        }
    }
}

/// The agents tab's profile pane: a solid pane, the profile 1 row and 1 column in.
fn draw_profile_sidebar(app: &mut App, frame: &mut Frame<'_>, side: Rect, agent: &Agent) {
    let lines = app.agent_preview(agent);
    let inner = Rect {
        x: side.x + 1,
        y: side.y + 1,
        width: side.width.saturating_sub(1),
        height: side.height.saturating_sub(1),
    };

    frame.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), inner);
    theme::fill(frame.buffer_mut(), side, theme::section());
}

fn draw_avatar_picker(frame: &mut Frame<'_>, inner: Rect, form: &mut Box<super::AgentForm>) {
    let color = agents::color(Some(agents::COLORS[form.color]));

    if let Some(picker) = form.picker.as_mut() {
        picker.render(frame, inner, color);
    }

    if let Some(picker) = form.color_picker.as_mut() {
        let name = form.name.text().trim().to_string();

        picker.render(frame, inner, &name, &form.sprite);
    }
}

fn form_label(text: &str, on: bool) -> Span<'static> {
    Span::styled(
        format!("{text:<10}"),
        if on { theme::accent_bold() } else { theme::muted() },
    )
}

fn draw_form_fields(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: impl Fn(&str, bool) -> Span<'static>,
) {
    draw_form_field_list(frame, form, rows, lab);
}

fn draw_form_field_list(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: impl Fn(&str, bool) -> Span<'static>,
) {
    let names = [
        "name", "space", "harness", "login", "model", "effort", "color", "mode", "style",
    ];

    for (i, name) in names.iter().enumerate() {
        if !form.shows(i) {
            form.areas[i] = Rect::default();
            continue;
        }

        draw_form_field_list_row(frame, form, rows, &lab, i, name);
    }
}

fn draw_form_field_list_row(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: &impl Fn(&str, bool) -> Span<'static>,
    i: usize,
    name: &&str,
) {
    let on = form.field == i;
    let row = rows[i];

    if on {
        theme::focus_row(frame.buffer_mut(), row);
    }

    frame.render_widget(Paragraph::new(Line::from(lab(name, on))), row);

    let indent = 10;
    let vr = Rect {
        x: row.x + indent,
        width: row.width.saturating_sub(indent),
        ..row
    };

    form.areas[i] = row;

    match i {
        F_MODEL if !form.is_claude() => frame.render_widget(Paragraph::new(model_id_line(form, on)), vr),
        F_NAME | F_HARNESS => {
            frame.render_widget(Paragraph::new("").style(theme::panel()), vr);
            let input = if i == 0 { &mut form.name } else { &mut form.harness };

            input.render(
                frame,
                Rect {
                    x: vr.x + 1,
                    width: vr.width.saturating_sub(2),
                    ..vr
                },
                on,
            );
        }
        F_COLOR => {
            frame.render_widget(
                Paragraph::new(crate::features::agents::color_picker::row(form.color, on)),
                vr,
            );
        }
        F_SPACE => frame.render_widget(Paragraph::new(form.space_line(on)), vr),
        F_SUBSCRIPTION => frame.render_widget(Paragraph::new(form.subscription_line(on)), vr),
        _ => {
            draw_form_choices(frame, form, i, on, vr);
        }
    }
}

fn draw_form_choices(frame: &mut Frame<'_>, form: &mut Box<super::AgentForm>, i: usize, on: bool, vr: Rect) {
    let labels: Vec<(String, Style)> = match i {
        F_MODEL => form.models.iter().map(|model| (model.clone(), theme::text())).collect(),
        F_EFFORT => agents::EFFORTS
            .iter()
            .map(|effort| (effort.to_string(), theme::text()))
            .collect(),
        F_MODE => agents::MODES
            .iter()
            .map(|mode| (mode.to_string(), theme::text()))
            .collect(),
        _ => form
            .styles
            .iter()
            .map(|(_, name)| (name.clone(), theme::text()))
            .collect(),
    };

    let cur = [form.model, form.effort, form.color, form.mode, form.style][i - F_MODEL];
    let mut spans = vec![Span::raw(" ")];

    for (j, (label, state)) in labels.into_iter().enumerate() {
        push_choice(on, cur, &mut spans, j, &label, state);
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), vr);
}

fn push_choice(on: bool, cur: usize, spans: &mut Vec<Span<'_>>, j: usize, label: &str, style: Style) {
    spans.push(Span::styled(format!(" {label} "), choice_style(j == cur, on, style)));
}

/// A choice of a choice row in STYLE: the CHOSEN one bold (ON: the row has the focus: the pill,
/// the row's 1 cursor), the others muted.
pub(super) fn choice_style(chosen: bool, on: bool, style: Style) -> Style {
    if !chosen {
        return theme::muted();
    }

    if on {
        return theme::pill().add_modifier(Modifier::BOLD);
    }

    style.add_modifier(Modifier::BOLD)
}

fn draw_form_note(
    frame: &mut Frame<'_>,
    global: Option<&str>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
) {
    let note = rows[9];

    let note_text = if form.field == F_EFFORT {
        "effort: global, ~/.claude/settings.json effortLevel · every Claude agent + Claude Code".to_string()
    } else if form.field == F_HARNESS {
        "enter: harnesses + accounts · type a new one: codex@work, claude@home/opus".to_string()
    } else if form.field == F_MODEL {
        format!(
            "enter: the models of {}{}",
            form.harness_name(),
            if form.is_claude() { " · ←→ cycle" } else { "" }
        )
    } else {
        form.style_note(global)
    };

    frame.render_widget(
        Paragraph::new(Line::styled(note_text, theme::muted())),
        Rect {
            x: note.x + 11,
            width: note.width.saturating_sub(11),
            ..note
        },
    );
}

fn draw_form_servers(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: impl Fn(&str, bool) -> Span<'static>,
) {
    let on = form.field == F_MCP;
    let mr = rows[10];

    form.areas[F_MCP] = mr;

    if on {
        theme::focus_row(frame.buffer_mut(), mr);
    }

    let mut spans = vec![lab("mcp", on), Span::raw(" ")];

    if form.mcp.is_empty() {
        spans.push(Span::styled(
            " 0 servers · settings › mcp servers: add one",
            theme::muted(),
        ));
    }

    for (j, (name, sel)) in form.mcp.iter().enumerate() {
        let style = match (on && j == form.mcp_cur, *sel) {
            (true, _) => theme::pill().add_modifier(Modifier::BOLD),
            (false, true) => theme::bold(),
            _ => theme::muted(),
        };

        spans.push(Span::styled(
            format!(" {} {name} ", if *sel { "☑" } else { "☐" }),
            style,
        ));
    }

    if on && !form.mcp.is_empty() {
        spans.push(Span::styled("  space: on / off", theme::muted()));
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), mr);
}

fn draw_form_categories(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: impl Fn(&str, bool) -> Span<'static>,
) -> crate::domain::avatar::Cat {
    let on = form.field == F_SET;
    let tr = rows[12];

    form.areas[F_SET] = tr;

    if on {
        theme::focus_row(frame.buffer_mut(), tr);
    }

    let cat = form.sprite.avatar.cat;
    let mut spans = vec![lab("avatars", on), Span::raw(" ")];

    for category in crate::domain::avatar::CATS {
        push_category(on, cat, &mut spans, category);
    }

    frame.render_widget(Paragraph::new(Line::from(spans)), tr);

    cat
}

fn push_category(
    on: bool,
    cat: crate::domain::avatar::Cat,
    spans: &mut Vec<Span<'_>>,
    category: crate::domain::avatar::Cat,
) {
    spans.push(Span::styled(
        format!(" {} ", category.name()),
        choice_style(category == cat, on, theme::bold()),
    ));
}

fn draw_form_avatar(
    frame: &mut Frame<'_>,
    form: &mut Box<super::AgentForm>,
    rows: &std::rc::Rc<[Rect]>,
    lab: impl Fn(&str, bool) -> Span<'static>,
    cat: crate::domain::avatar::Cat,
) {
    let on = form.field == F_SPRITE;
    let sr = rows[13];

    form.areas[F_SPRITE] = sr;
    frame.render_widget(Paragraph::new(Line::from(lab("avatar", on))), sr);
    let color = agents::color(Some(agents::COLORS[form.color]));
    let avatar = form.sprite.avatar;
    let side = vec![
        vec![Span::styled(
            format!("   {}", avatar.name()),
            if on { theme::bold() } else { theme::muted() },
        )],
        vec![Span::styled(
            format!(
                "   {} {}/{} · float {}x",
                cat.name(),
                avatar.idx + 1,
                cat.count(),
                avatar.speed
            ),
            theme::muted(),
        )],
        vec![],
        vec![Span::styled(
            "   enter: pick · r random",
            if on || form.field == F_SET {
                theme::muted()
            } else {
                Style::default().fg(theme::pal().overlay0)
            },
        )],
    ];

    frame.render_widget(
        Paragraph::new(sprites::lines(&form.sprite, color, side)),
        Rect {
            x: sr.x + 11,
            width: sr.width.saturating_sub(11),
            ..sr
        },
    );
}

fn draw_form_text(frame: &mut Frame<'_>, form: &mut Box<super::AgentForm>, rows: &std::rc::Rc<[Rect]>) {
    for (field, label_row, box_row, head) in [
        (F_VOICE, rows[15], rows[16], "voice · own tone on top of the style"),
        (F_PROMPT, rows[18], rows[19], "system prompt · standing instructions"),
    ] {
        let on = form.field == field;

        if on {
            theme::focus_row(frame.buffer_mut(), label_row);
        }

        frame.render_widget(
            Paragraph::new(Line::styled(
                head,
                if on { theme::accent_bold() } else { theme::muted() },
            )),
            label_row,
        );
        frame.render_widget(Paragraph::new("").style(theme::panel()), box_row);
        form.areas[field] = box_row;

        let input = if field == F_VOICE {
            &mut form.voice
        } else {
            &mut form.prompt
        };

        input.render(
            frame,
            Rect {
                x: box_row.x + 1,
                width: box_row.width.saturating_sub(2),
                ..box_row
            },
            on,
        );
    }

    // a long error takes the gap row above it too
    if let Some(error) = &form.error {
        let area = Rect {
            y: rows[20].y,
            height: rows[21].bottom().saturating_sub(rows[20].y),
            ..rows[21]
        };

        crate::ui::text_wrap::draw_foot(frame, area, error, Style::default().fg(theme::pal().error()), 2);
    }
}

fn draw_form_buttons(frame: &mut Frame<'_>, form: &mut Box<super::AgentForm>, rows: &[Rect]) -> Vec<(Rect, bool)> {
    let row = rows[22];
    let labels = [
        (
            true,
            if form.edit.is_some() {
                "  save (ctrl+s)  "
            } else {
                "  create (ctrl+s)  "
            },
        ),
        (false, "  cancel (esc)  "),
    ];
    let total: u16 = labels.iter().map(|(_, label)| label.width() as u16).sum::<u16>() + 2;
    let mut x = row.x + row.width.saturating_sub(total) / 2;
    let mut buttons = Vec::new();

    for (save, label) in labels {
        let focused = form.field == F_BUTTONS && save == form.save;

        let style = if focused {
            theme::tab(true, true)
        } else {
            theme::panel()
        };

        let area = Rect {
            x,
            y: row.y,
            width: label.width() as u16,
            height: 1,
        };

        frame.render_widget(Paragraph::new(label).style(style), area);
        buttons.push((area, save));
        x += area.width + 2;
    }

    buttons
}

/// The rows of the form (`draw_agent_form`): the space and subscription rows only when they show.
fn form_rows(form: &super::AgentForm) -> Vec<Constraint> {
    let mut rows: Vec<Constraint> = (0..=F_STYLE)
        .map(|field| Constraint::Length(u16::from(form.shows(field))))
        .collect();

    rows.extend([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(sprites::HEIGHT as u16),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(5),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
    ]);

    rows
}

/// The model row of a harness with 0 model list of its own: `▾` and the model id (ON: the pill),
/// then how to pick 1.
fn model_id_line(form: &super::AgentForm, on: bool) -> Line<'static> {
    let state = if on {
        theme::pill().add_modifier(Modifier::BOLD)
    } else {
        theme::bold()
    };

    Line::from(vec![
        Span::styled("▾", theme::accent()),
        Span::styled(format!(" {} ", form.model_id()), state),
        Span::styled(format!("  {} models: enter", form.harness_name()), theme::muted()),
    ])
}
