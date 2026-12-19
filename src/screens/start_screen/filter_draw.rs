use super::{App, Constraint, Frame, Layout, Rect, Tab};
use crate::ui::filter_row;

pub(super) fn draw_note_filter(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    if app.tab == Tab::Notes && app.note_list.filter.is_some() {
        draw_note_filter_label(app, frame, area);
    }
}

pub(super) fn draw_note_filter_label(app: &mut App, frame: &mut Frame<'_>, area: &mut Rect) {
    let Some(query) = app.note_list.filter.as_ref() else {
        return;
    };

    let [search, rest] = Layout::vertical([Constraint::Length(filter_row::HEIGHT), Constraint::Min(1)]).areas(*area);
    let look = filter_row::Look {
        place: "notes",
        focused: app.note_list.filter_editing,
        matches: "name or content",
        count: &filter_row::count(query, app.note_list.rows.len(), app.note_list.notes.files.len()),
        ..Default::default()
    };

    let input = (&mut app.note_list.filter_ta, query.as_str());

    filter_row::draw_query(frame, search, input, &look);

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
    let [search, space_row, rest] = Layout::vertical([
        Constraint::Length(filter_row::HEIGHT),
        Constraint::Length(space_h),
        Constraint::Min(1),
    ])
    .areas(*area);
    let query = app.agent_list.afilter.clone().unwrap_or_default();

    app.draw_agent_space_row(frame, inset(space_row));
    let shown: usize = app.avisible().iter().map(|(_, group)| group.len()).sum();

    let look = filter_row::Look {
        place: "agents",
        focused: app.agent_list.afilter_editing,
        matches: "name, harness or model",
        count: &filter_row::count(&query, shown, app.agent_list.agents.len()),
        ..Default::default()
    };

    let input = (&mut app.agent_list.afilter_ta, query.as_str());

    filter_row::draw_query(frame, search, input, &look);

    *area = rest;
}
