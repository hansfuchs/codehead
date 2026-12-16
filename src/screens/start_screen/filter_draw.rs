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

    if app.note_list.filter_editing {
        crate::ui::filter_row::draw_input(frame, row, &mut app.note_list.filter_ta, true, "", &count);
    } else {
        crate::ui::filter_row::draw_text(frame, row, query, false, "", &count);
    }

    *area = rest;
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

    app.draw_agent_space_row(frame, space_row);
    let shown: usize = app.avisible().iter().map(|(_, group)| group.len()).sum();

    let count = if query.is_empty() {
        String::new()
    } else {
        format!("{shown} of {} ", app.agent_list.agents.len())
    };

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    if app.agent_list.afilter_editing {
        crate::ui::filter_row::draw_input(frame, row, &mut app.agent_list.afilter_ta, true, "", &count);
    } else {
        let hint = "ctrl+f: filter by name, harness or model";

        crate::ui::filter_row::draw_text(frame, row, &query, false, hint, &count);
    }

    *area = rest;
}
