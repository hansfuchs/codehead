use super::{ACTIONS, Command, KeyCode, KeyEvent, Level, STARTS, TASKS, TextArea, dropdown};
use ratatui::crossterm::event::KeyModifiers;

impl Command {
    /// Key for the dropdown. true: used (the input must not see it).
    pub(crate) fn key(&mut self, key: KeyEvent, input: &mut TextArea) -> bool {
        key_command(self, key, input)
    }
}

struct MenuContext<'query> {
    at: crate::ui::textarea::Pos,
    query: &'query str,
    count: usize,
    depth: usize,
    menu: bool,
}

fn move_cursor(key: KeyEvent, input: &mut TextArea, context: &MenuContext<'_>, command: &mut Command) {
    let MenuContext {
        at,
        query,
        count,
        depth,
        menu,
    } = *context;

    command.cursor[depth] = if key.code == KeyCode::Up {
        (command.cursor[depth] + count - 1) % count
    } else {
        (command.cursor[depth] + 1) % count
    };

    // items: the item in the text at once
    if !menu
        && let Some(item) = command
            .matched
            .1
            .get(command.cursor[depth])
            .and_then(|&i| command.items.get(i))
    {
        let typed = format!("{}{query}", crate::infra::config::command_key());

        let insert = match super::level(depth, command) {
            Level::Items(kind) => super::item_text(input, at, kind, item),
            _ => item.insert.clone(),
        };

        command.preview.show(input, at, &typed, &insert);
    }
}

fn key_command(command: &mut Command, key: KeyEvent, input: &mut TextArea) -> bool {
    let Some((at, query)) = command.sync(input) else {
        return false;
    };

    let count = command.settle(&query);
    let depth = super::depth(command);

    // 1st level, 0 commands match the text: not a command, keys pass
    if depth == 0 && count == 0 {
        return false;
    }

    let plain = key.modifiers.is_empty();
    let menu = !matches!(super::level(depth, command), Level::Items(_));

    match key.code {
        KeyCode::Up | KeyCode::Down if plain && count > 0 => {
            move_cursor(
                key,
                input,
                &MenuContext {
                    at,
                    query: &query,
                    count,
                    depth,
                    menu,
                },
                command,
            );
        }
        KeyCode::PageUp if plain && count > 0 => {
            command.cursor[depth] = command.cursor[depth].saturating_sub(dropdown::MAX_ROWS);
        }
        KeyCode::PageDown if plain && count > 0 => {
            command.cursor[depth] = (command.cursor[depth] + dropdown::MAX_ROWS).min(count - 1);
        }
        KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown if plain => {}
        KeyCode::Tab | KeyCode::Enter if plain => super::activate(input, at, &query, command),
        // the send key on a command that runs at once (`>undo`): it runs, 0 message
        KeyCode::Enter if send_key(key) && depth == 0 && runs_at_once(command, &query) => {
            super::activate(input, at, &query, command);
        }
        KeyCode::Right if plain && menu && query.is_empty() && opens_on_right(command, depth) => {
            super::activate(input, at, &query, command);
        }
        KeyCode::Esc if plain => super::back(input, at, &query, command),
        // a filter char after a preview: the typed query again, the char after it
        KeyCode::Char(character)
            if (plain || key.modifiers == KeyModifiers::SHIFT)
                && !character.is_whitespace()
                && command.preview.revert(input) =>
        {
            return false;
        }
        KeyCode::Left | KeyCode::Backspace if plain && depth > 0 && query.is_empty() => {
            super::back(input, at, &query, command);
        }
        _ => return false,
    }

    true
}

/// cmd+enter / ctrl+enter: the prompt's send key.
fn send_key(key: KeyEvent) -> bool {
    !key.modifiers.is_empty() && (KeyModifiers::CONTROL | KeyModifiers::SUPER).contains(key.modifiers)
}

/// The 1st level's current row: a command that runs at once (0 text follows).
fn runs_at_once(command: &Command, query: &str) -> bool {
    super::menu(Level::Commands, query, command)
        .get(command.cursor[0])
        .is_some_and(|i| ACTIONS.contains(i) || STARTS.contains(i))
}

/// → opens the current row's next level (never runs a command, never picks a `sandbox` row).
fn opens_on_right(command: &Command, depth: usize) -> bool {
    match super::level(depth, command) {
        Level::Commands => super::menu(Level::Commands, "", command)
            .get(command.cursor[0])
            .is_some_and(|i| ![&ACTIONS[..], &STARTS, &TASKS].concat().contains(i)),
        Level::Sandbox => false,
        _ => true,
    }
}
