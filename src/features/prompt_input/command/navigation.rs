use super::{
    ACTIONS, Action, BRANCH, COMMANDS, COMPACT, Command, ControlFlow, HANDOFF, ISSUE, KINDS, Kind, Level, Pos, RELOAD,
    SEQUENCE, STARTS, TASKS, TOKENS, TextArea, UNDO, UnicodeWidthStr,
};

pub(super) fn reset(command: &mut Command) {
    command.at = None;
    command.path.clear();
    command.cursor = [0; 4];
    command.offset = [0; 4];
    command.repo = None;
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

/// Rows of menu LEVEL that match Q: indices into COMMANDS / KINDS / the `sandbox` rows. The
/// commands in their sections' order, in a section the best match first; the other menus: prefix
/// first, then names that hold Q; the repos bottom-up, the best match at the bottom. `branch`:
/// only with a thread.
pub(super) fn menu(level: Level, query: &str, command: &Command) -> Vec<usize> {
    let mut rows = ranked(level, query, command);

    if level == Level::Commands {
        rows.sort_by_key(|&i| COMMANDS[i].2);
    }

    if level == Level::Repos && !query.is_empty() {
        rows.reverse();
    }

    rows
}

/// The row of LEVEL's menu the cursor starts on for Q: the best match (0 text: the 1st row).
pub(super) fn best(level: Level, query: &str, command: &Command) -> usize {
    let Some(&first) = ranked(level, query, command).first() else {
        return 0;
    };

    self::menu(level, query, command)
        .iter()
        .position(|&i| i == first)
        .unwrap_or(0)
}

/// Rows of menu LEVEL that match Q, the best first: prefix, then names that hold Q.
fn ranked(level: Level, query: &str, command: &Command) -> Vec<usize> {
    let repos = if level == Level::Repos {
        super::repos::names(command)
    } else {
        Vec::new()
    };

    let names: Vec<(usize, &str)> = match level {
        Level::Commands => COMMANDS
            .iter()
            .enumerate()
            .filter(|(i, _)| shown(*i, command))
            .map(|(i, row)| (i, row.0))
            // `flow`: the command's name before the rename, so the old word still finds it
            .chain(shown(SEQUENCE, command).then_some((SEQUENCE, "flow")))
            .collect(),
        Level::Sandbox => super::sandbox::names(command),
        Level::Repos => repos.iter().map(|(i, name)| (*i, name.as_str())).collect(),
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
            .filter(|(_, name)| !name.starts_with(&lower) && crate::domain::matcher::fuzzy(&lower, name).is_some())
            .map(|(i, _)| *i),
    );

    let mut seen = std::collections::HashSet::new();

    rows.retain(|i| seen.insert(*i));

    rows
}

/// The widest row of ITEMS: its label, its detail 2 columns after it.
pub(super) fn items_width(items: &[super::Item]) -> usize {
    items
        .iter()
        .map(|item| match item.detail.width() {
            0 => item.label.width(),
            detail => item.label.width() + detail + 2,
        })
        .max()
        .unwrap_or(0)
}

pub(super) fn set_items(command: &mut Command) {
    command.items_w = items_width(&command.items);

    command.matched = (String::new(), super::repos::visible(command, ""));
    command.seen = None;
}

/// 1 level deeper, the command's action, or the item into the text.
pub(super) fn activate(input: &mut TextArea, at: Pos, query: &str, command: &mut Command) {
    let depth = self::depth(command);

    match self::level(depth, command) {
        Level::Commands => {
            if let ControlFlow::Break(()) = activate_command(input, at, query, command) {
                return;
            }
        }
        Level::Kinds => {
            let Some(&i) = self::menu(Level::Kinds, query, command).get(command.cursor[1]) else {
                return;
            };

            let kind = KINDS[i].0;

            command.cursor[1] = i;
            command.repo = None;

            // threads: their repos first (`repos::skip_single`: 1 repo, its threads at once)
            command.path.push(if kind == Kind::Threads {
                Level::Repos
            } else {
                Level::Items(kind)
            });

            command.load(kind);
        }
        Level::Repos => super::repos::open(query, command),
        Level::Items(kind) => {
            let Some(item) = command
                .matched
                .1
                .get(command.cursor[depth])
                .and_then(|&i| command.items.get(i))
            else {
                return;
            };

            let text = super::item_text(input, at, kind, item);

            input.replace_to_cursor(at, &format!("{text} "));
            self::reset(command);
            return;
        }
        Level::Sandbox => {
            super::sandbox::pick(input, at, query, command);
            return;
        }
    }

    command.seen = None;

    if !query.is_empty() {
        input.replace_to_cursor(at, &crate::infra::config::command_key().to_string());
    }
}

/// Thread commands only with a thread, task-screen commands only without; `issue`: with a tracker.
fn shown(i: usize, command: &Command) -> bool {
    if STARTS.contains(&i) {
        return !command.can_branch && (i != ISSUE || command.issues);
    }

    !(ACTIONS.contains(&i) || TASKS.contains(&i) || i == super::SANDBOX) || command.can_branch
}

pub(super) fn activate_command(input: &mut TextArea, at: Pos, query: &str, command: &mut Command) -> ControlFlow<()> {
    let Some(&i) = self::menu(Level::Commands, query, command).get(command.cursor[0]) else {
        return ControlFlow::Break(());
    };

    command.cursor[0] = i;

    if ACTIONS.contains(&i) || STARTS.contains(&i) {
        // the `>text` goes, the host / view runs the command
        input.replace_to_cursor(at, "");
        self::reset(command);
        command.action = Some(action_of(i));
        return ControlFlow::Break(());
    }

    if TASKS.contains(&i) {
        // `>sub ` / `>split ` stays in the text: the task follows (@agent, #shortcut, any
        // text); the send runs it
        input.replace_to_cursor(at, &format!(">{} ", COMMANDS[i].0));
        self::reset(command);
        return ControlFlow::Break(());
    }

    match i {
        super::SKILLS => {
            command.path.push(Level::Items(Kind::Skills));
            command.load(Kind::Skills);
        }
        super::SANDBOX => command.path.push(Level::Sandbox),
        _ => command.path.push(Level::Kinds),
    }

    ControlFlow::Continue(())
}

/// 1 level back; on the 1st: closed for this `>`.
pub(super) fn back(input: &mut TextArea, at: Pos, query: &str, command: &mut Command) {
    if command.path.pop().is_none() {
        command.closed = Some(at);
        self::reset(command);
        return;
    }

    // the parent keeps its row; `seen` holds the empty filter the parent comes back with
    command.seen = Some((self::depth(command), String::new()));

    if !query.is_empty() {
        input.replace_to_cursor(at, &crate::infra::config::command_key().to_string());
    }
}

fn action_of(i: usize) -> Action {
    match i {
        BRANCH => Action::Branch,
        HANDOFF => Action::Handoff,
        RELOAD => Action::Reload,
        TOKENS => Action::Tokens,
        COMPACT => Action::Compact,
        UNDO => Action::Undo,
        ISSUE => Action::Issue,
        _ => Action::Sequence,
    }
}
