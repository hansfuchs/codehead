use super::{KeyCode, KeyEvent, KeyModifiers, View};

impl View {
    pub(super) fn key_controls(&mut self, key: KeyEvent) -> Option<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // tool runs, thoughts, the tokens box: rows of ctrl+. and alt+m (0 key of their own)
        match key.code {
            KeyCode::Char('v') if ctrl => {
                return Some(paste_clipboard(self));
            }

            _ => {}
        }

        None
    }
}

fn paste_clipboard(view: &mut View) -> bool {
    let pasted = view.prompt.paster.clipboard();

    view.prompt_paste(pasted);

    false
}
