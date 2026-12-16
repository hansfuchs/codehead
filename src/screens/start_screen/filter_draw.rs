use super::{App, Constraint, Frame, Layout, Paragraph, Rect, Tab, theme};

pub(super) fn draw_note_filter(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    if app.tab == Tab::Notes && app.note_list.filter.is_some() {
        draw_note_filter_label(app, frame, area);
    }
}

pub(super) fn draw_note_filter_label(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    let Some(query) = app.note_list.filter.as_ref() else {
        return;
    };

    let [row, _, rest] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(1)]).areas(*area);
    let count = format!("{} of {} ", app.note_list.rows.len(), app.note_list.notes.files.len());

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    let input = (&mut app.note_list.filter_ta, query.as_str());

    crate::ui::filter_row::draw_query(frame, inset(row), input, app.note_list.filter_editing, "", &count);

    *area = rest;
}

/// ROW from the column of the list's text on, its bg 1 column further left.
pub(super) fn inset(row: Rect) -> Rect {
    Rect {
        x: row.x + 1,
        width: row.width.saturating_sub(1),
        ..row
    }
}

pub(super) fn draw_agent_filter(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    if matches!(app.tab, Tab::Agents | Tab::New) {
        draw_agent_filter_label(app, frame, area);
    }
}

pub(super) fn draw_agent_filter_label(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    let space_h = u16::from(app.agent_space_shown());
    let [row, space_row, _, rest] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(space_h),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(*area);
    let query = app.agent_list.afilter.clone().unwrap_or_default();

    app.draw_agent_space_row(frame, inset(space_row));
    let shown: usize = app.avisible().iter().map(|(_, group)| group.len()).sum();

    let count = if query.is_empty() {
        String::new()
    } else {
        format!("{shown} of {} ", app.agent_list.agents.len())
    };

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    let editing = app.agent_list.afilter_editing;

    let hint = if editing {
        ""
    } else {
        "ctrl+f: filter by name, harness or model"
    };

    let input = (&mut app.agent_list.afilter_ta, query.as_str());

    crate::ui::filter_row::draw_query(frame, inset(row), input, editing, hint, &count);

    *area = rest;
}
