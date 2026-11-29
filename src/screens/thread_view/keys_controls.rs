use super::{KeyCode, KeyEvent, KeyModifiers, Pasted, View};

impl View {
    pub(super) fn key_controls(&mut self, key: KeyEvent) -> Option<bool> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

        // tool runs, thoughts, the tokens box: rows of ctrl+. and ctrl+p (0 key of their own)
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

    match pasted {
        Pasted::Text(text) => view.prompt.input.paste(&text),
        Pasted::File { path, marker } => {
            view.prompt.input.insert(&marker);
            view.prompt.attachments.push((marker, path));
        }
        Pasted::Nothing => view.toast("clipboard: 0 image, 0 text"),
    }

    false
}
