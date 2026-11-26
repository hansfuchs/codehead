use super::{
    ACTIONS, Action, BRANCH, COMMANDS, COMPACT, Command, ControlFlow, HANDOFF, KINDS, Kind, Level, Pos, RELOAD, SHIP,
    TASKS, TOKENS, TextArea, UnicodeWidthStr,
};

pub(super) fn reset(command: &mut Command) {
    command.at = None;
    command.path.clear();
    command.cursor = [0; 3];
    command.offset = [0; 3];
    command.seen = None;
    command.items.clear();
    command.matched = (String::new(), Vec::new());
    command.loading = false;
    command.source = None;
}

/// Index of the open level (0: commands).
pub(super) fn depth(command: &Command) -> usize {
    command.path.len()
}

pub(super) fn level(depth: usize, command: &Command) -> Level {
    if depth == 0 {
        Level::Commands
    } else {
        command.path[depth - 1]
    }
}

/// Rows of menu LEVEL that match Q (prefix first, then names that hold Q): indices into
/// COMMANDS / KINDS. `branch`: only with a thread.
pub(super) fn menu(level: Level, query: &str, command: &Command) -> Vec<usize> {
    let names: Vec<(usize, &str)> = match level {
        Level::Commands => COMMANDS
            .iter()
            .enumerate()
            .filter(|(i, _)| !(ACTIONS.contains(i) || TASKS.contains(i)) || command.can_branch)
            .map(|(i, row)| (i, row.0))
            .collect(),
        _ => KINDS.iter().enumerate().map(|(i, row)| (i, row.1)).collect(),
    };

    let lower = query.to_lowercase();
    let mut rows: Vec<usize> = names
        .iter()
        .filter(|(_, name)| name.starts_with(&lower))
        .map(|(i, _)| *i)
        .collect();

    rows.extend(
        names
            .iter()
            .filter(|(_, name)| !name.starts_with(&lower) && crate::domain::notes::fuzzy(&lower, name).is_some())
            .map(|(i, _)| *i),
    );

    rows
}

pub(super) fn set_items(command: &mut Command) {
    command.items_w = command
        .items
        .iter()
        .map(|item| {
            item.label.width()
                + if item.detail.is_empty() {
                    0
                } else {
                    item.detail.width() + 2
                }
        })
        .max()
        .unwrap_or(0);

    command.matched = (String::new(), (0..command.items.len()).collect());
    command.seen = None;
}

/// 1 level deeper, the command's action, or the item into the text.
pub(super) fn activate(ta: &mut TextArea, at: Pos, query: &str, command: &mut Command) {
    let depth = self::depth(command);

    match self::level(depth, command) {
        Level::Commands => {
            if let ControlFlow::Break(()) = activate_command(ta, at, query, command) {
                return;
            }
        }
        Level::Kinds => {
            let Some(&i) = self::menu(Level::Kinds, query, command).get(command.cursor[1]) else {
                return;
            };

            command.cursor[1] = i;
            command.path.push(Level::Items(KINDS[i].0));
            command.load(KINDS[i].0);
        }
        Level::Items(kind) => {
            let Some(item) = command
                .matched
                .1
                .get(command.cursor[depth])
                .and_then(|&i| command.items.get(i))
            else {
                return;
            };

            let text = super::mention_text(ta, at, kind, &item.insert);

            ta.replace_to_cursor(at, &format!("{text} "));
            self::reset(command);
            return;
        }
    }

    command.seen = None;

    if !query.is_empty() {
        ta.replace_to_cursor(at, &crate::infra::config::command_key().to_string());
    }
}

pub(super) fn activate_command(ta: &mut TextArea, at: Pos, query: &str, command: &mut Command) -> ControlFlow<()> {
    let Some(&i) = self::menu(Level::Commands, query, command).get(command.cursor[0]) else {
        return ControlFlow::Break(());
    };

    command.cursor[0] = i;

    if ACTIONS.contains(&i) {
        // the `>text` goes, the host / view runs the command
        ta.replace_to_cursor(at, "");
        self::reset(command);
        command.action = Some(action_of(i));
        return ControlFlow::Break(());
    }

    if TASKS.contains(&i) {
        // `>sub ` / `>split ` stays in the text: the task follows (@agent, #shortcut, any
        // text); the send runs it
        ta.replace_to_cursor(at, &format!(">{} ", COMMANDS[i].0));
        self::reset(command);
        return ControlFlow::Break(());
    }

    match i {
        super::SKILLS => {
            command.path.push(Level::Items(Kind::Skills));
            command.load(Kind::Skills);
        }
        _ => command.path.push(Level::Kinds),
    }

    ControlFlow::Continue(())
}

/// 1 level back; on the 1st: closed for this `>`.
pub(super) fn back(ta: &mut TextArea, at: Pos, query: &str, command: &mut Command) {
    if command.path.pop().is_none() {
        command.closed = Some(at);
        self::reset(command);
        return;
    }

    // the parent keeps its row; `seen` holds the empty filter the parent comes back with
    command.seen = Some((self::depth(command), String::new()));

    if !query.is_empty() {
        ta.replace_to_cursor(at, &crate::infra::config::command_key().to_string());
    }
}

fn action_of(i: usize) -> Action {
    match i {
        BRANCH => Action::Branch,
        HANDOFF => Action::Handoff,
        RELOAD => Action::Reload,
        TOKENS => Action::Tokens,
        COMPACT => Action::Compact,
        SHIP => Action::Ship,
        _ => Action::Flow,
    }
}
