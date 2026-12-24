use super::{EditForm, KINDS, KeyCode, KeyEvent, KeyModifiers, McpTab, Modal, Server};

pub(super) fn modal_key(key: KeyEvent, mcp_tab: &mut McpTab) {
    let Some(modal) = mcp_tab.modal.take() else {
        return;
    };

    mcp_tab.modal = match modal {
        Modal::Info {
            title,
            lines,
            login,
            edit,
        } => match key.code {
            KeyCode::Char('l') if login.is_some() => {
                let (harness, name) = login.unwrap_or_default();

                mcp_tab.login(&harness, name);
                None
            }
            KeyCode::Char('e') if edit.is_some() => mcp_tab
                .servers
                .iter()
                .find(|server| Some(&server.name) == edit.as_ref())
                .map(|server| Modal::Edit(Box::new(EditForm::of(Some(server))))),
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => None,
            _ => Some(Modal::Info {
                title,
                lines,
                login,
                edit,
            }),
        },
        Modal::Confirm { text, then } => match key.code {
            KeyCode::Char('y') | KeyCode::Enter => {
                mcp_tab.run(then);
                mcp_tab.modal.take()
            }
            KeyCode::Esc | KeyCode::Char('n') => None,
            _ => Some(Modal::Confirm { text, then }),
        },
        Modal::Agents(pick) => agents_key(key, mcp_tab, pick),
        Modal::Edit(form) => edit_server_key(key, mcp_tab, form),
    };
}

fn agents_key(key: KeyEvent, mcp_tab: &mut McpTab, mut pick: super::Pick) -> Option<Modal> {
    match key.code {
        KeyCode::Esc => None,
        KeyCode::Up => {
            pick.cursor = pick.cursor.saturating_sub(1);
            Some(Modal::Agents(pick))
        }
        KeyCode::Down => {
            pick.cursor = (pick.cursor + 1).min(pick.rows.len().saturating_sub(1));
            Some(Modal::Agents(pick))
        }
        KeyCode::Char(' ') => {
            if let Some(row) = pick.rows.get_mut(pick.cursor) {
                row.1 = !row.1;
            }

            Some(Modal::Agents(pick))
        }
        // every agent of the harness of the cursor row: on, or off when all are on
        KeyCode::Char('h') => {
            if let Some(harness) = pick.rows.get(pick.cursor).map(|row| row.0.harness.clone()) {
                let all = pick.rows.iter().filter(|row| row.0.harness == harness).all(|row| row.1);

                toggle_harness_agents(&mut pick, all, &harness);
            }

            Some(Modal::Agents(pick))
        }
        KeyCode::Enter => {
            super::save_agents(&pick, mcp_tab);
            None
        }
        _ => Some(Modal::Agents(pick)),
    }
}

fn toggle_harness_agents(selection: &mut super::Pick, all: bool, harness: &str) {
    for row in selection.rows.iter_mut().filter(|row| row.0.harness == harness) {
        row.1 = !all;
    }
}

fn edit_server_key(key: KeyEvent, mcp_tab: &mut McpTab, mut form: Box<EditForm>) -> Option<Modal> {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    match key.code {
        // esc: closes; edits only on a 2nd esc (esc never drops edits unasked)
        KeyCode::Esc => {
            if crate::ui::textarea::esc_drops(&mut mcp_tab.esc_at, form.edited()) {
                None
            } else {
                super::say("esc again: drop the edits · ctrl+s: save", false, mcp_tab);
                Some(Modal::Edit(form))
            }
        }
        KeyCode::Char('s') if ctrl => super::save_edit(form, mcp_tab),
        KeyCode::Enter if form.field == 4 => super::save_edit(form, mcp_tab),
        KeyCode::Down if !(form.field == 3 && key.code == KeyCode::Down && !super::secrets_at_end(&form)) => {
            form.field = (form.field + 1).min(4);
            Some(Modal::Edit(form))
        }
        KeyCode::Up if !(form.field == 3 && key.code == KeyCode::Up && !super::secrets_at_start(&form)) => {
            form.field = form.field.saturating_sub(1);
            Some(Modal::Edit(form))
        }
        KeyCode::Left | KeyCode::Right if form.field == 1 => {
            let step = if key.code == KeyCode::Right { 1 } else { KINDS.len() - 1 };

            form.set_kind((form.kind + step) % KINDS.len());
            Some(Modal::Edit(form))
        }
        KeyCode::Char(' ') if form.field == 4 => {
            form.auto_allow = !form.auto_allow;
            Some(Modal::Edit(form))
        }
        KeyCode::Enter if form.field < 3 => {
            form.field += 1;
            Some(Modal::Edit(form))
        }
        _ => {
            match form.field {
                0 => {
                    form.name.key(key);
                }
                2 => {
                    form.target.key(key);
                }
                3 => {
                    form.secrets.key(key);
                }
                _ => {}
            }

            Some(Modal::Edit(form))
        }
    }
}

/// A form's save ended: the lists, the agents picker for a new server; an error: the form again.
pub(super) fn edit_saved(
    form: Box<EditForm>,
    result: Result<(Server, Vec<Server>), String>,
    mcp_tab: &mut McpTab,
) -> Option<Modal> {
    let (server, all) = match result {
        Ok(value) => value,
        Err(why) => {
            super::say(why, true, mcp_tab);
            return Some(Modal::Edit(form));
        }
    };

    mcp_tab.servers = all;
    super::say(
        format!("{}: saved · agents start it at their next message", server.name),
        false,
        mcp_tab,
    );
    super::probe(mcp_tab);

    if form.old.is_none() {
        return Some(super::open_agents(&server.name, mcp_tab));
    }

    None
}
