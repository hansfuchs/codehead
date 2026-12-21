use std::ops::ControlFlow;

use super::{
    Ask, Block, BorderType, Borders, Clear, Edit, EditorLayout, Focus, Frame, Library, Line, Modifier, Paragraph,
    PickRow, Rect, SequencesTab, Span, Style, canvas, list_names, sequences, theme,
};
use crate::domain::naming::counted;

impl SequencesTab {
    pub(crate) fn draw_editor(&mut self, frame: &mut Frame, area: Rect, active: bool) {
        draw_editor_sequences_tab(self, frame, area, active);
    }

    fn draw_field(
        context: EditorLayout<'_, '_, '_, '_, '_>,
        i: usize,
        label: &mut &'static str,
        input: &mut crate::ui::textarea::TextArea,
        shared: &mut bool,
    ) -> ControlFlow<()> {
        let EditorLayout {
            frame,
            active,
            focus,
            field_rects,
            field,
            inner,
            y,
            multi_h,
            cur_rect,
        } = context;
        if *y >= inner.bottom() {
            return ControlFlow::Break(());
        }

        let on = i == field;
        let label_style = if on { theme::accent_bold() } else { theme::muted() };

        let label = if *shared {
            format!("{label} (shared)")
        } else {
            label.to_string()
        };

        frame.render_widget(
            Paragraph::new(Line::styled(label, label_style)),
            Rect {
                y: *y,
                height: 1,
                ..inner
            },
        );
        *y += 1;

        let input_h = if input.is_single() {
            1
        } else {
            multi_h.min(inner.bottom().saturating_sub(*y))
        };

        let input_area = Rect {
            y: *y,
            height: input_h.max(1).min(inner.bottom().saturating_sub(*y).max(1)),
            ..inner
        };

        input.render(frame, input_area, active && on && focus == Focus::Editor);
        field_rects.push((input_area, i));

        if on {
            *cur_rect = input_area;
        }

        *y += input_area.height;

        ControlFlow::Continue(())
    }
    pub(crate) fn step_editor_title(lib: &Library, name: &String) -> (String, Option<String>) {
        let users: Vec<String> = lib
            .users_of(name)
            .iter()
            .map(|sequence| sequence.name.clone())
            .collect();

        (
            format!(" step {name} "),
            (!users.is_empty()).then(|| {
                format!(
                    "! an edit changes {}: {}",
                    counted(users.len(), "sequence"),
                    list_names(&users)
                )
            }),
        )
    }
    pub(crate) fn shared_node_editor_title(lib: &Library, i: usize, step_name: &String) -> (String, Option<String>) {
        let users: Vec<String> = lib
            .users_of(step_name)
            .iter()
            .map(|sequence| sequence.name.clone())
            .collect();

        (
            format!(
                " {} · shared step {step_name} · used in {} ",
                i + 1,
                counted(users.len(), "sequence")
            ),
            Some(format!(
                "! done when + text: an edit changes {}: {} · ctrl+f: fork as a one-off",
                counted(users.len(), "sequence"),
                list_names(&users)
            )),
        )
    }
    pub(crate) fn draw_ask(&mut self, frame: &mut Frame, right: Rect) {
        draw_ask_sequences_tab(self, frame, right);
    }
    pub(crate) fn draw_picker(&mut self, frame: &mut Frame, right: Rect, bounds: Rect) {
        draw_picker_sequences_tab(self, frame, right, bounds);
    }
}
pub(crate) fn step_pick_text(name: &String, tab: &mut SequencesTab) -> (String, String) {
    let step = tab.lib.step(name);

    (
        format!("✓ {name}"),
        step.map_or_default(|step| {
            format!(
                "{} · {}",
                step.description,
                counted(tab.lib.users_of(name).len(), "sequence")
            )
        }),
    )
}
pub(crate) fn draw_picker_line(
    frame: &mut Frame<'_>,
    cur: usize,
    list: Rect,
    offset: usize,
    index: usize,
    row: &PickRow,
    tab: &mut SequencesTab,
) {
    let row_area = Rect {
        y: list.y + (index - offset) as u16,
        height: 1,
        ..list
    };
    let on = index == cur;

    let (label, detail) = match row {
        PickRow::Kind(kind) => kind_pick_text(*kind),
        PickRow::OneOff(text) => (
            format!("◆ one-off: {text}"),
            "this sequence only · s later: save as step".to_string(),
        ),
        PickRow::NewStep(name) => (
            format!("+ new step {name}"),
            "shared: every sequence can use it".to_string(),
        ),
        PickRow::Step(name) => step_pick_text(name, tab),
    };

    let style = if on {
        theme::pill().add_modifier(Modifier::BOLD)
    } else {
        theme::text()
    };

    let label_w = 32.min(usize::from(row_area.width) / 2);
    let line = Line::from(vec![
        Span::styled(
            format!("{:<label_w$} ", crate::ui::thread_card::fit(&label, label_w)),
            style,
        ),
        Span::styled(
            crate::ui::thread_card::fit(&detail, usize::from(row_area.width).saturating_sub(label_w + 1)),
            if on { style } else { theme::muted() },
        ),
    ]);

    frame.render_widget(
        Paragraph::new(line).style(if on { style } else { Style::default() }),
        row_area,
    );
}

fn draw_editor_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, area: Rect, active: bool) {
    let Some(editor) = state.editor.as_mut() else { return };

    let (title, warning) = match &editor.what {
        Edit::Step(name) => SequencesTab::step_editor_title(&state.lib, name),
        Edit::Node(i, Some(step_name)) => SequencesTab::shared_node_editor_title(&state.lib, *i, step_name),
        Edit::Node(i, None) => (format!(" {} · one-off step ", i + 1), None),
    };

    let inner = draw_editor_frame(frame, area, title, editor.gate);
    let mut y = inner.y;

    for row in warning.map_or_default(|warning| crate::ui::text_wrap::rows_max(&warning, usize::from(inner.width), 2)) {
        frame.render_widget(
            Paragraph::new(Line::styled(row, theme::fg(theme::pal().caution()))),
            Rect { y, height: 1, ..inner },
        );
        y += 1;
    }

    let field_count = editor.fields.len();
    let singles = editor.fields.iter().filter(|(_, input, _)| input.is_single()).count() as u16;
    let multis = (field_count as u16).saturating_sub(singles).max(1);
    let room = inner.bottom().saturating_sub(y);
    let multi_h = (room.saturating_sub(singles * 2) / multis).saturating_sub(1).max(2);
    let mut cur_rect = Rect::default();

    for (i, (label, input, shared)) in editor.fields.iter_mut().enumerate() {
        if let ControlFlow::Break(()) = SequencesTab::draw_field(
            EditorLayout {
                frame,
                active,
                field: editor.field,
                focus: state.focus,
                field_rects: &mut state.hit_regions.field_rects,
                inner,
                y: &mut y,
                multi_h,
                cur_rect: &mut cur_rect,
            },
            i,
            label,
            input,
            shared,
        ) {
            break;
        }
    }

    let input = &editor.fields[editor.field].1;

    state.shortcuts.render(frame, input, frame.area(), cur_rect);
}

fn draw_ask_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, right: Rect) {
    let Some((what, input)) = state.ask.as_mut() else {
        return;
    };

    let label = match what {
        Ask::NewSequence => "new sequence: name".to_string(),
        Ask::DuplicateSequence => "duplicate sequence: name".into(),
        Ask::RenameSequence => "sequence name".into(),
        Ask::NewStep => "new step: name".into(),
        Ask::DuplicateStep => "duplicate step: name".into(),
        Ask::RenameStep => "rename step (every sequence follows)".into(),
        Ask::Promote(_) => "save as shared step: name".into(),
        Ask::LoopUntil(..) => "loop: until (the condition that ends it)".into(),
        Ask::Outcome(..) => "gate outcome: label".into(),
    };

    let width = right.width.min(64);
    let area = Rect {
        x: right.x,
        y: right.y + 2,
        width,
        height: 4,
    };

    frame.render_widget(Clear, area);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(format!(" {label} "), theme::accent_bold()))
        .title_bottom(theme::frame_hints("enter: ok · esc: cancel", area.width).right_aligned());
    let inner = block.inner(area);

    frame.render_widget(block, area);
    let inner = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        height: 1,
        ..inner
    };

    input.render(frame, inner, true);
}

fn draw_picker_sequences_tab(state: &mut SequencesTab, frame: &mut Frame, right: Rect, bounds: Rect) {
    let Some((input, cur)) = state.picker.as_ref() else {
        return;
    };

    let rows = state.pick_rows(&input.text());
    let cur = *cur;
    let width = right.width.min(80);
    let height = (rows.len() as u16 + 4).min(bounds.height.saturating_sub(4)).max(6);
    let area = Rect {
        x: right.x,
        y: right.y + 2,
        width,
        height: height.min(right.height.saturating_sub(2)),
    };

    frame.render_widget(Clear, area);
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(" add step ", theme::accent_bold()))
        .title_bottom(
            theme::frame_hints("type: search · ↑↓: move · enter: add · esc: close", area.width).right_aligned(),
        );
    let inner = block.inner(area);

    frame.render_widget(block, area);
    let inner = Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    };

    if let Some((input, _)) = state.picker.as_mut() {
        input.render(frame, Rect { height: 1, ..inner }, true);
    }

    let list = Rect {
        y: inner.y + 2,
        height: inner.height.saturating_sub(2),
        ..inner
    };
    let offset = crate::ui::dropdown::fit(0, cur, rows.len(), usize::from(list.height));

    for (index, row) in rows.iter().enumerate().skip(offset).take(usize::from(list.height)) {
        draw_picker_line(frame, cur, list, offset, index, row, state);
    }
}

fn draw_editor_frame(frame: &mut Frame, area: Rect, title: String, gate: bool) -> Rect {
    let block = Block::new()
        .borders(Borders::ALL)
        .border_type(BorderType::Plain)
        .border_style(theme::accent())
        .title(Span::styled(title, theme::accent_bold()))
        .title_bottom(
            theme::frame_hints(
                &format!(
                    "ctrl+g: gate ({}) · ctrl+s: save · esc: close",
                    if gate { "on" } else { "off" }
                ),
                area.width,
            )
            .right_aligned(),
        );
    let inner = block.inner(area);

    frame.render_widget(Clear, area);
    frame.render_widget(block, area);

    Rect {
        x: inner.x + 1,
        width: inner.width.saturating_sub(2),
        ..inner
    }
}

/// A kind row of the picker: its glyph and name, what it does as it is added.
fn kind_pick_text(kind: sequences::Kind) -> (String, String) {
    let (glyph, name, _) = canvas::kind_look(kind);

    let detail = match kind {
        sequences::Kind::Check => "runs the confirmed checks · red: back to the step above",
        sequences::Kind::If => "goes on when the check above passed · else back, max 3",
        sequences::Kind::Gate => "asks you · skips when the check above passed",
        _ => "pushes and opens a draft PR · own branch only",
    };

    (format!("{glyph} {name}"), detail.to_string())
}
