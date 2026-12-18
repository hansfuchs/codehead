use super::{Act, CardsAt, KeyCode, KeyEvent, KeyModifiers, Out, ThreadList};

impl ThreadList {
    pub(super) fn list_key(&mut self, key: KeyEvent) -> Out {
        list_key_thread_list(self, key)
    }
}

fn cursor_up_or_tabs(thread_list: &mut ThreadList) {
    if thread_list.cursor > 0 {
        thread_list.cursor -= 1;
    } else if thread_list.cards_at != CardsAt::Lines {
        thread_list.focus = thread_list.above_list();
    }
}

fn toggle_selected(count: usize, thread_list: &mut ThreadList) {
    if let Some(id) = thread_list.current().map(|card| card.id.clone()) {
        if !thread_list.sel.remove(&id) {
            thread_list.sel.insert(id);
        }

        if thread_list.cursor + 1 < count {
            thread_list.cursor += 1;
        }
    }
}

fn host_view_key(key: KeyEvent, thread_list: &mut ThreadList) -> Out {
    match key.code {
        KeyCode::Esc if !thread_list.filter.text().is_empty() => {
            thread_list.filter.set_text("");
            Out::None
        }
        KeyCode::Char(_) | KeyCode::Backspace if !key.modifiers.contains(KeyModifiers::CONTROL) => {
            thread_list.type_filter(key);
            Out::None
        }
        _ => Out::Pass,
    }
}

/// The sidebar keys on the cards (0 letters: they filter). True: KEY moved the cursor.
fn cursor_key(thread_list: &mut ThreadList, key: &KeyEvent, count: usize) -> bool {
    use crate::ui::sidebar_nav::{Letters, Move};

    match crate::ui::sidebar_nav::key(key, thread_list.cursor, count, Letters::Off) {
        Some(Move::Past(true)) => cursor_up_or_tabs(thread_list),
        Some(Move::Row(i)) => thread_list.cursor = i,
        Some(Move::Past(false)) => {}
        _ => return false,
    }

    true
}

fn open_actions(thread_list: &mut ThreadList) {
    if !thread_list.acts().is_empty() {
        thread_list.job_state.actions = Some(0);
    }
}

fn step_repo_key(key: KeyEvent, thread_list: &mut ThreadList) -> Out {
    thread_list.step_repo(if key.code == KeyCode::Right { 1 } else { -1 });
    Out::None
}

fn list_key_thread_list(state: &mut ThreadList, key: KeyEvent) -> Out {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let count = state.visible().len();
    let cards = state.view.cards();

    match key.code {
        KeyCode::Right if !ctrl && cards && state.unfold() => return Out::None,
        KeyCode::Left if !ctrl && cards && state.fold() => return Out::None,
        KeyCode::Left | KeyCode::Right if !ctrl && state.cards_at != CardsAt::Lines => {
            return step_repo_key(key, state);
        }
        _ => {}
    }

    // the host's views: the host moves its rows (↑ on its top row: `focus_views`)
    if !cards {
        return host_view_key(key, state);
    }

    if cursor_key(state, &key, count) {
        return Out::None;
    }

    match key.code {
        KeyCode::Enter => return state.run(Act::Open),
        _ if crate::ui::context_menu::is_key(&key) => {
            open_actions(state);
        }
        // space on an empty filter picks (a query with a space still types it)
        KeyCode::Char(' ') if state.filter.text().is_empty() => toggle_selected(count, state),
        KeyCode::Esc if !state.filter.text().is_empty() => {
            state.filter.set_text("");
            state.cursor = 0;
        }
        KeyCode::Esc if !state.sel.is_empty() => state.sel.clear(),
        KeyCode::Esc => return Out::Pass,
        _ => state.type_filter(key),
    }

    Out::None
}
