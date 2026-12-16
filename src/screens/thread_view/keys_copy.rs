use super::{Duration, Exit, Instant, KeyCode, KeyEvent, KeyModifiers, View};

impl View {
    pub(super) fn key_copy(&mut self, key: KeyEvent) -> Option<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        match key.code {
            KeyCode::Char('c') if ctrl && self.selection.sel.is_some() => {
                copy_selected_stream(self);

                self.selection.sel = None;
                return Some(false);
            }
            // ctrl+c: the prompt's selection → copy; else quit on a 2nd ctrl+c within 1 s. The
            // prompt's text stays: a copy key never clears what was typed
            KeyCode::Char('c') if ctrl => {
                return Some(copy_or_quit(self));
            }

            _ => {}
        }

        None
    }
}

fn copy_or_quit(view: &mut View) -> bool {
    if let Some(text) = view.prompt.input.selected_text() {
        view.copy(&text);
        return false;
    }

    if view
        .keys
        .last_ctrl_c
        .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
    {
        view.exit = Exit::Quit;
        return true;
    }

    view.keys.last_ctrl_c = Some(Instant::now());
    view.toast(crate::features::code::quit_toast());

    false
}

fn copy_selected_stream(view: &mut View) {
    if let Some(text) = view.selected() {
        view.copy(&text);
    }
}
