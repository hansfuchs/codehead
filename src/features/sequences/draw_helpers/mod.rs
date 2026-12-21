use super::{
    Ask, Block, BorderType, Borders, Clear, Edit, Focus, Frame, Layer, Library, Line, Modifier, Paragraph, PickRow,
    Rect, SequencesTab, Span, Step, Style, Sub, Target, UnicodeWidthStr, canvas, list_names, sequences, theme,
};

impl SequencesTab {
    pub(super) fn draw_list(&mut self, frame: &mut Frame, list: Rect, active: bool) {
        let indices = self.list();
        let shown = usize::from(list.height);
        let offset = crate::ui::dropdown::fit(0, self.at, indices.len(), shown);

        for (row, &i) in indices.iter().enumerate().skip(offset).take(shown) {
            draw_list_row(frame, list, active, offset, row, i, self);
        }

        crate::ui::filter_row::mark(frame.buffer_mut(), list, &self.filter);

        if indices.is_empty() {
            frame.render_widget(
                Paragraph::new(Line::styled(" 0 matches · n: new", theme::muted())),
                Rect { height: 1, ..list },
            );
        }
    }

    pub(super) fn draw_sequence(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        draw_sequence_sequences_tab(self, frame, area, active);
    }

    pub(super) fn draw_step(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        draw_step_sequences_tab(self, frame, area, active);
    }
}

fn draw_step_details(frame: &mut Frame<'_>, area: Rect, step: &Step, users: &[String], mut lines: Vec<Line<'_>>) {
    let field_line = |key: &str, value: String| {
        Line::from(vec![
            Span::styled(format!("{key:<10}"), theme::muted()),
            Span::styled(value, theme::text()),
        ])
    };

    lines.push(field_line("done when", step.done.clone()));

    if !step.needs.is_empty() {
        lines.push(field_line("needs", step.needs.join(", ")));
    }

    lines.push(field_line(
        "used in",
        if users.is_empty() {
            "no sequences".into()
        } else {
            users.join(", ")
        },
    ));
    lines.push(Line::raw(""));

    for line in step.text.lines() {
        lines.push(Line::styled(line.to_string(), theme::text()));
    }

    frame.render_widget(Paragraph::new(lines).wrap(ratatui::widgets::Wrap { trim: false }), area);
}

fn draw_list_row(
    frame: &mut Frame<'_>,
    list: Rect,
    active: bool,
    offset: usize,
    row: usize,
    i: usize,
    tab: &mut SequencesTab,
) {
    let area = Rect {
        y: list.y + (row - offset) as u16,
        height: 1,
        ..list
    };
    let on = row == tab.at;

    let (label, detail) = match tab.sub {
        Sub::Sequences => {
            let sequence = &tab.lib.sequences[i];

            let tag = match (sequence.layer, sequence.edited) {
                (Layer::Repo, _) => "repo",
                (_, true) => "✎",
                (Layer::User, _) => "★",
                _ => "",
            };

            (sequence.name.clone(), format!("{tag} {}", sequence.steps.len()))
        }
        Sub::Steps => {
            let step = &tab.lib.steps[i];
            let used_in = tab.lib.users_of(&step.name).len();

            let tag = match (step.layer, step.edited) {
                (Layer::Repo, _) => "repo ",
                (_, true) => "✎ ",
                _ => "",
            };

            (step.name.clone(), format!("{tag}{used_in}"))
        }
    };

    let style = match (on, active && tab.focus == Focus::List && !tab.filtering) {
        (true, true) => theme::pill().add_modifier(Modifier::BOLD),
        (true, false) => theme::panel().add_modifier(Modifier::BOLD),
        _ => theme::text(),
    };

    let detail_w = detail.width() + 1;
    let label = crate::ui::thread_card::fit(
        &format!(" {label}"),
        usize::from(area.width).saturating_sub(detail_w + 1),
    );
    let pad = usize::from(area.width).saturating_sub(label.width() + detail_w);
    let line = Line::from(vec![
        Span::styled(format!("{label}{}", " ".repeat(pad)), style),
        Span::styled(format!("{detail} "), if on { style } else { theme::muted() }),
    ]);

    frame.render_widget(Paragraph::new(line), area);
    tab.hit_regions.rows.push((area, row));
}

struct EditorLayout<'frame, 'buffer, 'rects, 'y, 'cur> {
    frame: &'frame mut Frame<'buffer>,
    active: bool,
    focus: Focus,
    field_rects: &'rects mut Vec<(Rect, usize)>,
    field: usize,
    inner: Rect,
    y: &'y mut u16,
    multi_h: u16,
    cur_rect: &'cur mut Rect,
}

mod editor_draw;
mod inspector;
use inspector::draw_node_details;

fn draw_sequence_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, area: Rect, active: bool) {
    let Some(sequence) = state.sequence.clone() else {
        frame.render_widget(
            Paragraph::new(Line::styled("n: a new sequence", theme::muted())),
            Rect { height: 1, ..area },
        );
        return;
    };

    let nodes = sequences::resolve(&sequence, &state.lib);

    let area = draw_sequence_header(frame, area, &sequence, nodes.len());

    let editor_h = if state.editor.is_some() {
        (area.height / 2).max(10).min(area.height.saturating_sub(6))
    } else {
        0
    };

    let errs = sequence_errors(&nodes);

    let (error_rows, foot_style) = foot_rows(&nodes, &errs, state.node, usize::from(area.width));
    let errors_h = error_rows.len() as u16;

    // a wide screen: the canvas left, the inspector of the card under the cursor right
    let (rail_w, detail) = split_rail(area, editor_h);
    let rail = Rect {
        y: area.y + 3,
        width: rail_w,
        height: area
            .height
            .saturating_sub(3 + editor_h + errors_h + u16::from(editor_h > 0)),
        ..area
    };

    if let (Some(detail), Some(node)) = (detail, nodes.get(state.node)) {
        draw_node_details(frame, detail, node, &nodes);
    }

    draw_canvas(state, frame, rail, (&nodes, &errs), active);

    if let Some(target) = state.target {
        draw_target_hint(frame, area, target, &nodes);
    }

    let y = draw_sequence_errors(frame, area, rail.bottom(), (error_rows, foot_style));

    if editor_h > 0 {
        let editor_area = Rect {
            y: y + 1,
            height: editor_h,
            ..area
        };

        state.draw_editor(frame, editor_area, active);
    }
}

/// The cards of NODES in RAIL, the cursor kept in view, ERRS in red.
fn draw_canvas(
    state: &mut SequencesTab,
    frame: &mut Frame,
    rail: Rect,
    (nodes, errs): (&[crate::engine::sequences::Resolved], &[(usize, String)]),
    active: bool,
) {
    let errors: Vec<usize> = errs.iter().map(|(i, _)| *i).collect();
    let slots = canvas::slots(rail.height, nodes.len());

    state.rail_off = crate::ui::dropdown::fit(state.rail_off, state.node + 1, nodes.len() + 1, slots.max(1));
    let view = canvas::View {
        cursor: (state.focus != Focus::List).then_some(state.node),
        focus: active && matches!(state.focus, Focus::Rail),
        offset: state.rail_off,
        errors: &errors,
    };

    state.hit_regions.rail_rows = canvas::draw(frame.buffer_mut(), rail, nodes, &view);

    if nodes.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::styled("0 steps · a: add a step", theme::muted())),
            Rect {
                y: rail.y + canvas::TRIGGER_ROWS,
                height: 1,
                ..rail
            }
            .intersection(rail),
        );
    }
}

/// From this width the canvas leaves room for the inspector of the card under the cursor.
const WIDE_RAIL: u16 = 96;

/// The rail's width in AREA and the details pane right of it (a wide screen, 0 editor open).
fn split_rail(area: Rect, editor_h: u16) -> (u16, Option<Rect>) {
    if area.width < WIDE_RAIL || editor_h > 0 {
        return (area.width, None);
    }

    // a card (46) and its arcs with their labels: the inspector right next to them
    let rail_w = area.width.saturating_sub(36).min(68);
    let detail = Rect {
        x: area.x + rail_w + 2,
        y: area.y + 3,
        width: area.width.saturating_sub(rail_w + 2),
        height: area.height.saturating_sub(3),
    };

    (rail_w, Some(detail))
}

fn draw_step_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, area: Rect, active: bool) {
    if state.editor.is_some() {
        state.draw_editor(frame, area, active);
        return;
    }

    let Some(step) = state.cur_step().cloned() else {
        frame.render_widget(
            Paragraph::new(Line::styled("n: a new step", theme::muted())),
            Rect { height: 1, ..area },
        );
        return;
    };

    let users: Vec<String> = state
        .lib
        .users_of(&step.name)
        .iter()
        .map(|sequence| sequence.name.clone())
        .collect();
    let lines = vec![
        Line::from(vec![
            Span::styled(step.name.clone(), theme::bold()),
            Span::styled(
                format!(
                    " · {}{}",
                    if step.edited {
                        "edited built-in"
                    } else {
                        step.layer.label()
                    },
                    if step.gate { " · gate" } else { "" }
                ),
                theme::muted(),
            ),
        ]),
        Line::styled(step.description.clone(), theme::muted()),
        Line::raw(""),
    ];

    draw_step_details(frame, area, &step, &users, lines);
}

/// The sequence's name row and its description (max. 2 rows). Returns AREA moved down by the
/// description's 2nd row, if any: the rows below keep their offsets.
fn draw_sequence_header(
    frame: &mut Frame,
    area: Rect,
    sequence: &crate::engine::sequences::Sequence,
    node_count: usize,
) -> Rect {
    let layer = match (sequence.layer, sequence.edited) {
        (_, true) => "edited built-in · ctrl+d: reset".to_string(),
        (layer, _) => layer.label().to_string(),
    };

    let room = usize::from(area.width);
    let name = Span::styled(crate::ui::thread_card::fit(&sequence.name, room), theme::bold());
    let about = crate::ui::thread_card::fit(
        &format!(
            " · {} · {layer}{}",
            crate::domain::naming::counted(node_count, "step"),
            super::budget_label(sequence)
        ),
        room.saturating_sub(name.width()),
    );
    let head = Line::from(vec![name, Span::styled(about, theme::muted())]);

    frame.render_widget(Paragraph::new(head), Rect { height: 1, ..area });

    let description = crate::ui::text_wrap::rows_max(&sequence.description, usize::from(area.width), 2);
    let extra = (description.len() as u16)
        .saturating_sub(1)
        .min(area.height.saturating_sub(4));

    frame.render_widget(
        Paragraph::new(
            description
                .into_iter()
                .map(|row| Line::styled(row, theme::muted()))
                .collect::<Vec<_>>(),
        ),
        Rect {
            y: area.y + 1.min(area.height),
            height: (1 + extra).min(area.height.saturating_sub(1)),
            ..area
        },
    );

    Rect {
        y: area.y + extra,
        height: area.height - extra,
        ..area
    }
}

fn sequence_errors(nodes: &[crate::engine::sequences::Resolved]) -> Vec<(usize, String)> {
    nodes
        .iter()
        .enumerate()
        .flat_map(|(i, node)| node.errors.iter().map(move |error| (i, error.clone())))
        .chain(nodes.iter().enumerate().flat_map(|(i, node)| {
            sequences::unknown_shortcuts(&node.text)
                .into_iter()
                .map(move |shortcut| (i, format!("#{shortcut}: 0 shortcut")))
        }))
        .collect()
}

fn draw_target_hint(frame: &mut Frame, area: Rect, target: Target, nodes: &[crate::engine::sequences::Resolved]) {
    let what = match target {
        Target::Loop(i) => format!(
            "loop of {}: back to which step? ↑↓ enter",
            nodes.get(i).map_or("", |node| node.title.as_str())
        ),
        Target::Outcome(i) => format!(
            "gate outcome of {}: to which step? ↑↓ enter",
            nodes.get(i).map_or("", |node| node.title.as_str())
        ),
    };

    frame.render_widget(
        Paragraph::new(Line::styled(what, theme::accent_bold())),
        Rect {
            y: area.y + 2,
            height: 1,
            ..area
        },
    );
}

/// The first 3 ERRS as rows of max. WIDTH columns: max. 4 rows, a cut one ends in `…`.
fn error_rows(errs: &[(usize, String)], cursor: usize, width: usize) -> Vec<String> {
    let text = cursor_first(errs.to_vec(), cursor)
        .iter()
        .take(3)
        .map(|(i, error)| format!("! {}: {error}", i + 1))
        .collect::<Vec<_>>()
        .join("\n");

    crate::ui::text_wrap::rows_max(&text, width, 4)
}

/// ROWS of the card at CURSOR first: a narrow screen has 0 inspector, the foot says it.
fn cursor_first(mut rows: Vec<(usize, String)>, cursor: usize) -> Vec<(usize, String)> {
    rows.sort_by_key(|(i, _)| *i != cursor);
    rows
}

/// Under the canvas: its errors, else its lint (`⚠`), those of the card at CURSOR first, as rows
/// of max. WIDTH columns.
fn foot_rows(
    nodes: &[crate::engine::sequences::Resolved],
    errs: &[(usize, String)],
    cursor: usize,
    width: usize,
) -> (Vec<String>, Style) {
    if !errs.is_empty() {
        return (
            error_rows(errs, cursor, width),
            Style::default().fg(theme::pal().error()),
        );
    }

    let text = cursor_first(sequences::lint(nodes), cursor)
        .iter()
        .take(2)
        .map(|(i, text)| format!("⚠ {} {}: {text}", i + 1, nodes[*i].title))
        .collect::<Vec<_>>()
        .join("\n");

    (
        crate::ui::text_wrap::rows_max(&text, width, 3),
        Style::default().fg(theme::pal().caution()),
    )
}

fn draw_sequence_errors(frame: &mut Frame, area: Rect, mut y: u16, (rows, style): (Vec<String>, Style)) -> u16 {
    for row in rows {
        frame.render_widget(Paragraph::new(Line::styled(row, style)), Rect { y, height: 1, ..area });
        y += 1;
    }

    y
}
