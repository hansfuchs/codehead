use super::{App, Constraint, Frame, Layout, Paragraph, Rect, Tab, theme};

pub(super) fn draw_note_filter(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    if app.tab == Tab::Notes {
        draw_note_filter_label(app, frame, area);
    }
}

pub(super) fn draw_note_filter_label(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    let [row, _, rest] =
        Layout::vertical([Constraint::Length(1), Constraint::Length(1), Constraint::Min(1)]).areas(*area);
    let focused = !app.tabs_focus && !app.sidebar_keys();

    let count = if app.note_list.filter.is_some() {
        format!("{} of {} ", app.note_list.rows.len(), app.note_list.notes.files.len())
    } else {
        String::new()
    };

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    crate::ui::filter_row::draw_input(frame, inset(row), &mut app.note_list.filter_ta, focused, "", &count);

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

    app.draw_agent_space_row(frame, inset(space_row));
    let shown: usize = app.avisible().iter().map(|(_, group)| group.len()).sum();

    let count = if app.agent_list.afilter_ta.is_empty() {
        String::new()
    } else {
        format!("{shown} of {} ", app.agent_list.agents.len())
    };

    frame.render_widget(Paragraph::new("").style(theme::panel()), row);

    let focused = app.agent_cards_keys();

    crate::ui::filter_row::draw_input(frame, inset(row), &mut app.agent_list.afilter_ta, focused, "", &count);

    *area = rest;
}
