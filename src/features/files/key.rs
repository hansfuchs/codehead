use super::{Act, Entry, KeyCode, KeyEvent, KeyModifiers, PathBuf, Source, View, share, store};

impl View {
    pub(crate) fn key(&mut self, key: KeyEvent) -> Act {
        key_view(self, key)
    }

    /// TEXT pasted into the filter. False: it has not the keys.
    pub(crate) fn paste(&mut self, text: &str) -> bool {
        if self.filter_input.filtering {
            change_filter(self, |filter| filter.paste(text));
        }

        self.filter_input.filtering
    }

    fn close_filter(&mut self) {
        close_filter(self);
    }
}

fn clear_filter(view: &mut View) {
    view.filter_input.filtering &= !view.filter_input.filter.is_empty();
    view.filter_input.filter.set_text("");
    view.rebuild();
}

fn change_filter(view: &mut View, change: impl FnOnce(&mut crate::ui::textarea::TextArea)) {
    let before = view.filter_input.filter.text();

    change(&mut view.filter_input.filter);

    if view.filter_input.filter.text() != before {
        view.rebuild();
        view.at = 0;
        view.text_preview.scroll = 0;
    }
}

fn close_filter(view: &mut View) {
    clear_filter(view);
}

fn key_view(view: &mut View, key: KeyEvent) -> Act {
    // the filter input: typing filters; ↑↓ move; enter keeps the matches; esc clears, then leaves
    if view.filter_input.filtering {
        match key.code {
            KeyCode::Esc => {
                view.close_filter();
            }
            KeyCode::Enter => view.filter_input.filtering = false,
            KeyCode::Down => view.step(1),
            KeyCode::Up => view.step(-1),
            _ => change_filter(view, |filter| _ = filter.key(key)),
        }

        return Act::None;
    }

    // ctrl+f: the filter (the only key to it, in every list)
    if crate::ui::textarea::is_filter_key(&key) {
        view.filter_input.filtering = true;
        return Act::None;
    }

    // a letter with ctrl / alt / ⌘: 0 view key (alt+S never shares)
    if matches!(key.code, KeyCode::Char(_))
        && key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    {
        return Act::None;
    }

    let armed = view
        .share_task
        .share_armed
        .take()
        .filter(|armed_at| armed_at.elapsed() < std::time::Duration::from_secs(3));
    let page = usize::from(view.preview.height.saturating_sub(3)).max(1);

    list_key(view, key, armed, page)
}

/// The sidebar keys on the list. True: KEY was 1 of them.
fn cursor_key(view: &mut View, key: &KeyEvent) -> bool {
    use crate::ui::sidebar_nav::{Letters, Move};

    match crate::ui::sidebar_nav::key(key, view.at, view.visible.len(), Letters::On) {
        Some(Move::Row(i)) => {
            view.at = i;
            view.text_preview.scroll = 0;
        }
        Some(Move::Past(_)) => {}
        _ => return false,
    }

    true
}

fn list_key(view: &mut View, key: KeyEvent, armed: Option<std::time::Instant>, page: usize) -> Act {
    if cursor_key(view, &key) {
        return Act::None;
    }

    match key.code {
        // space / b: the preview 1 page down / up, as in a pager
        KeyCode::Char(' ') => view.text_preview.scroll += page,
        KeyCode::Char('b') => view.text_preview.scroll = view.text_preview.scroll.saturating_sub(page),
        // e: the file in the IDE, as on every screen; a web page in the browser
        KeyCode::Char('e') => return view.cur().map_or(Act::None, Entry::open),
        // enter: the path into the prompt (a reference for the next message); y: the path copied
        KeyCode::Enter => return view.cur().map_or(Act::None, |entry| Act::Prompt(entry.path.clone())),
        KeyCode::Char('y') => return view.cur().map_or(Act::None, |entry| view.copy_path(entry)),
        KeyCode::Char('r') => view.refresh(true),
        // S S: share the thread's home repo files (commit those paths, push if tracked)
        KeyCode::Char('S') => {
            let Some(home) = crate::infra::config::home_repo() else {
                return Act::Toast("0 home repo (setting home)".into());
            };

            if armed.is_none() {
                view.share_task.share_armed = Some(std::time::Instant::now());
                return Act::Toast("S again: commit + push the thread's home repo files".into());
            }

            // never `Source::Tree`: other threads' and the owner's own files of the repo
            let paths: Vec<PathBuf> = view
                .files
                .iter()
                .filter(|entry| matches!(entry.source, Source::Agent | Source::Note))
                .map(|entry| entry.path.clone())
                .collect();
            let title = store::load(&view.id).map_or_default(|thread| thread.title);
            let run = move || share(&home, &paths, &title).unwrap_or_else(|error| format!("share: {error}"));

            // 4 git runs: off the UI thread (tests: at once)
            if cfg!(test) {
                return Act::Toast(run());
            }

            let (tx, rx) = crate::infra::bus::channel();

            view.share_task.shared = Some(rx);

            std::thread::spawn(move || {
                let _ = tx.send(run());
            });

            return Act::Toast("sharing…".into());
        }
        _ => {}
    }

    Act::None
}
