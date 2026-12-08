use super::{App, Field, Instant, MouseEvent, MouseEventKind, Position, Screen};

pub(super) fn mouse_compose(app: &mut App, event: MouseEvent, at: Position, down: bool) -> bool {
    if app.compose.screen != Screen::Compose {
        return false;
    }

    // the flow switch's steps: any click closes them, the click goes on
    if down {
        app.flow_selection.flow_switch = None;
    }

    // drafts dropdown: a click on a row loads it, a click next to it closes it
    if app.drafts_mouse(event, at) || app.menus_wheel(event) || mouse_compose_menus(app, at, down) {
        return true;
    }

    if app.sidebar_mouse(event, at, down) || mouse_compose_fields(app, event, at, down) {
        return true;
    }

    if mouse_compose_agents(app, event, at, down) {
        return true;
    }

    app.compose.title.mouse(event);
    app.compose.prompt.mouse(event);

    for input in [&mut app.compose.title, &mut app.compose.prompt] {
        if let Some(chars) = input.copied.take() {
            app.overlays.toast = Some((format!("copied {chars} chars"), Instant::now(), false));
        }
    }

    true
}

pub(super) fn mouse_compose_menus(app: &mut App, at: Position, down: bool) -> bool {
    // flow dropdown: a click on a flow opens its steps, on a step picks it, next to them closes it
    if app.flow_selection.flow_menu.is_some() {
        if down {
            app.flow_menu_click(at);
        }

        return true;
    }

    if app.task_access.panel.is_some() {
        app.access_panel_click(at, down);
        return true;
    }

    // issue picker: a click on a row picks it, a click next to it closes it
    if app.issues.menu.is_some() {
        if down {
            match app
                .preview
                .regions
                .issue_rows
                .iter()
                .find(|(rect, _)| rect.contains(at))
            {
                Some(&(_, i)) => app.pick_issue(i),
                None => app.issues.menu = None,
            }
        }

        return true;
    }

    // project dropdown: a click on a row picks it, a click next to it closes it
    if app.project_selection.proj_menu.is_some() {
        if down {
            match app.preview.regions.proj_rows.iter().find(|(rect, _)| rect.contains(at)) {
                Some(&(_, i)) => app.toggle_project(i, true),
                None => app.project_selection.proj_menu = None,
            }
        }

        return true;
    }

    // where dropdown: a click on a row picks it, a click next to it closes it
    if app.repository.where_menu.is_some() {
        if down {
            match app
                .preview
                .regions
                .where_rows
                .iter()
                .find(|(rect, _)| rect.contains(at))
            {
                Some(&(_, i)) => app.pick_where(i),
                None => app.repository.where_menu = None,
            }
        }

        return true;
    }

    // repo picker: a click on a dir moves there (left: current dir, right: into it), a
    // click outside of it closes it
    if let Some(picker) = app.repository.repo_pick.as_mut() {
        if down && !picker.click(at.x, at.y) && !app.preview.regions.repo_pick.contains(at) {
            app.repository.repo_pick = None;
        }

        return true;
    }

    false
}

pub(super) fn mouse_compose_fields(app: &mut App, event: MouseEvent, at: Position, down: bool) -> bool {
    if down && app.preview.regions.drafts.contains(at) {
        app.compose.field = Field::Drafts;
        app.draft_selection.draft_btn = 0;
        app.open_drafts();
        return true;
    }

    if down && app.preview.regions.files_button.contains(at) {
        app.compose.field = Field::Drafts;
        app.draft_selection.draft_btn = 2;

        if app.compose.attachments.is_some() {
            app.close_compose_files();
            app.draft_selection.draft_btn = 2;
        } else {
            app.open_compose_files();
        }

        return true;
    }

    if down && app.preview.regions.save_draft.contains(at) {
        app.compose.field = Field::Drafts;
        app.draft_selection.draft_btn = 1;
        app.save_draft();
        return true;
    }

    if app.mention_on() {
        if down
            && app
                .compose
                .mention
                .mouse(event, &mut app.compose.prompt, &app.agent_list.agents)
        {
            return true;
        }

        if app.compose.command.mouse(event, &mut app.compose.prompt)
            || app.compose.shortcuts.mouse(event, &mut app.compose.prompt)
            || app.compose.paths.mouse(event, &mut app.compose.prompt)
        {
            return true;
        }
    }

    if down && let Some(&(_, i)) = app.preview.regions.opts.iter().find(|(rect, _)| rect.contains(at)) {
        app.compose.field = Field::Opts;
        app.toggle_opt(i);
        return true;
    }

    mouse_task_focus(app, at, down)
}

pub(super) fn mouse_compose_agents(app: &mut App, event: MouseEvent, at: Position, down: bool) -> bool {
    if down && let Some(&(_, i)) = app.preview.regions.menu_rows.iter().find(|(rect, _)| rect.contains(at)) {
        app.compose.field = Field::Agents;
        app.compose.pick_cursor = i;
        app.toggle_pick();
    }

    if app.preview.regions.task_agents.contains(at)
        && let Some(handled) = scroll_agent_grid(app, event)
    {
        return handled;
    }

    false
}

pub(super) fn scroll_agent_grid(app: &mut App, event: MouseEvent) -> Option<bool> {
    let dy = match event.kind {
        MouseEventKind::ScrollUp => -1,
        MouseEventKind::ScrollDown => 1,
        _ => 0,
    };

    if dy != 0 {
        app.compose.field = Field::Agents;

        if let Some(i) = App::grid_step(&app.compose.pick_places, app.compose.pick_cursor, 0, dy) {
            app.compose.pick_cursor = i;
        }

        return Some(true);
    }

    None
}

pub(super) fn mouse_task_focus(app: &mut App, at: Position, down: bool) -> bool {
    if down && app.preview.regions.start_button.contains(at) {
        app.start();
        return true;
    }

    if down && app.preview.regions.more_button.contains(at) {
        app.more_options();
        return true;
    }

    if down {
        if app.compose.title.area().contains(at) {
            app.compose.field = Field::Title;
        } else if app.compose.prompt.area().contains(at) {
            app.compose.field = Field::Prompt;
        } else if app.preview.regions.repo_row.contains(at) {
            app.compose.field = Field::Repo;
            app.open_repo_pick();
            return true;
        } else if app.preview.regions.proj_row.contains(at)
            && let Some(place) = app.place_row()
        {
            app.compose.field = place;
            open_place_row(app, place);
            return true;
        } else if app.preview.regions.access_row.contains(at) {
            app.compose.field = Field::Access;
            app.open_task_access();
            return true;
        } else if app.preview.regions.where_row.contains(at) {
            app.compose.field = Field::Where;
            app.open_where();
            return true;
        } else if app.preview.regions.notes_label.contains(at) {
            app.compose.field = Field::Notes;
            app.open_notes();
            return true;
        }
    }

    false
}

impl App {
    /// The wheel over an open dropdown of the task (flows + steps, projects, where, the repo
    /// picker): its ↑ / ↓ key. True: a dropdown is open (its area takes the wheel).
    pub(super) fn menus_wheel(&mut self, event: MouseEvent) -> bool {
        if !matches!(event.kind, MouseEventKind::ScrollUp | MouseEventKind::ScrollDown) {
            return false;
        }

        flow_menu_wheel(self, event)
            || proj_menu_wheel(self, event)
            || issue_menu_wheel(self, event)
            || where_menu_wheel(self, event)
            || repo_pick_wheel(self, event)
    }
}

fn flow_menu_wheel(app: &mut App, event: MouseEvent) -> bool {
    use crate::ui::list_nav::{is_wheel, rows_area, wheel_key};

    let Some((cursor, sub)) = app
        .flow_selection
        .flow_menu
        .as_ref()
        .map(|menu| (menu.cursor, menu.sub))
    else {
        return false;
    };

    let steps = rows_area(&app.preview.regions.flow_steps);

    let key = match sub {
        Some((step, _)) if is_wheel(event, steps) => wheel_key(event, steps, step, app.flow_steps(cursor).len()),
        _ => {
            let count = app.flow_selection.flow_lib.flows.len() + 1;

            wheel_key(event, app.preview.regions.flow_menu, cursor, count)
        }
    };

    if let Some(key) = key {
        app.flow_menu_key(key);
    }

    true
}

fn open_place_row(app: &mut App, place: Field) {
    if place == Field::Issue {
        app.open_issues();
    } else {
        app.open_projects();
    }
}

fn issue_menu_wheel(app: &mut App, event: MouseEvent) -> bool {
    let Some((cursor, query)) = app.issues.menu.as_ref().map(|menu| (menu.cursor, menu.query.clone())) else {
        return false;
    };

    let count = app.issue_rows(&query).len();
    let area = crate::ui::list_nav::rows_area(&app.preview.regions.issue_rows);

    if let Some(key) = crate::ui::list_nav::wheel_key(event, area, cursor, count) {
        app.issue_key(key);
    }

    true
}

fn proj_menu_wheel(app: &mut App, event: MouseEvent) -> bool {
    let Some((cursor, query)) = app
        .project_selection
        .proj_menu
        .as_ref()
        .map(|menu| (menu.cursor, menu.query.clone()))
    else {
        return false;
    };

    let count = app.proj_rows(&query).len();
    let area = crate::ui::list_nav::rows_area(&app.preview.regions.proj_rows);

    if let Some(key) = crate::ui::list_nav::wheel_key(event, area, cursor, count) {
        app.proj_key(key);
    }

    true
}

fn where_menu_wheel(app: &mut App, event: MouseEvent) -> bool {
    let Some((cursor, query)) = app
        .repository
        .where_menu
        .as_ref()
        .map(|menu| (menu.cursor, menu.query.clone()))
    else {
        return false;
    };

    let count = app.where_rows(&query).len();
    let area = crate::ui::list_nav::rows_area(&app.preview.regions.where_rows);

    if let Some(key) = crate::ui::list_nav::wheel_key(event, area, cursor, count) {
        app.where_key(key);
    }

    true
}

fn repo_pick_wheel(app: &mut App, event: MouseEvent) -> bool {
    let area = app.preview.regions.repo_pick;

    let Some(picker) = app.repository.repo_pick.as_mut() else {
        return false;
    };

    if let Some(key) = crate::ui::list_nav::wheel_key(event, area, picker.cursor, picker.shown().len()) {
        let _ = picker.key(key);
    }

    true
}
