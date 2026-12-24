use super::{App, F_HARNESS, F_MODEL, F_NAME, F_PROMPT, F_VOICE, Instant, Modal, MouseEvent, Position};

/// The wheel over the form's open harness / model dropdown: its cursor moves. True: it took it.
fn form_pick_wheel(app: &mut App, event: MouseEvent) -> bool {
    let area = crate::ui::list_nav::rows_area(&app.preview.regions.form_rows);

    let Some(Modal::Agent(form)) = &app.overlays.modal else {
        return false;
    };
    let Some(cursor) = form.pick.as_ref().map(|pick| pick.cursor) else {
        return false;
    };

    if !crate::ui::list_nav::is_wheel(event, area) {
        return false;
    }

    let Some(Modal::Agent(mut form)) = app.overlays.modal.take() else {
        return true;
    };

    if let Some(key) = crate::ui::list_nav::wheel_key(event, area, cursor, app.pick_items(&form).len()) {
        app.form_pick_key(&mut form, key);
    }

    app.overlays.modal = Some(Modal::Agent(form));

    true
}

/// The file picker over the agent form: keys only.
fn file_picker_open(app: &App) -> bool {
    matches!(&app.overlays.modal, Some(Modal::Agent(form)) if form.picker.is_some())
}

pub(super) fn mouse_agent_form(app: &mut App, event: MouseEvent, at: Position, down: bool) -> bool {
    if file_picker_open(app) || form_pick_wheel(app, event) {
        return true;
    }

    let Some(Modal::Agent(form)) = &mut app.overlays.modal else {
        return false;
    };

    // the color picker: a click on a swatch takes it, 0 click through to the form
    if let Some(picker) = form.color_picker.as_mut() {
        if down && let crate::features::agents::color_picker::Act::Take(color) = picker.click(at) {
            form.color = color;
            form.color_picker = None;
        }

        return true;
    }

    let opens = if down && form.pick.is_none() {
        [F_HARNESS, F_MODEL].into_iter().find(|&i| form.areas[i].contains(at))
    } else {
        None
    };

    if down && (form.pick.is_some() || opens.is_some()) {
        let Some(Modal::Agent(mut form)) = app.overlays.modal.take() else {
            return true;
        };

        match opens {
            Some(i) => {
                form.field = i;
                app.open_form_pick(&mut form, i == F_MODEL);
            }
            None => app.form_pick_click(&mut form, at),
        }

        app.overlays.modal = Some(Modal::Agent(form));
        return true;
    }

    if down && let Some(i) = form.areas.iter().position(|rect| rect.contains(at)) {
        form.field = i;
    }

    let field = form.field;

    for (i, input) in [
        (F_NAME, &mut form.name),
        (F_HARNESS, &mut form.harness),
        (F_VOICE, &mut form.voice),
        (F_PROMPT, &mut form.prompt),
    ] {
        if i == field
            && input.mouse(event)
            && let Some(chars) = input.copied.take()
        {
            app.overlays.toast = Some((format!("copied {chars} chars"), Instant::now(), false));
        }
    }

    if down && let Some(&(_, save)) = app.preview.regions.buttons.iter().find(|(rect, _)| rect.contains(at)) {
        let Some(Modal::Agent(form)) = app.overlays.modal.take() else {
            return true;
        };

        if save {
            app.save_agent(form);
        }
    }

    true
}
