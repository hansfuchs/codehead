use super::{KeyCode, KeyEvent, KeyModifiers, Path, ShellComp, TextArea, context};

impl ShellComp {
    /// Key K (shell mode's prompt TA, DIR its dir, `thread_commands` the thread's `!commands`). True: used.
    pub(crate) fn key(&mut self, key: KeyEvent, input: &mut TextArea, dir: &Path, thread_commands: &[String]) -> bool {
        key_shell_comp(self, key, input, dir, thread_commands)
    }
}

fn open_forced_completion(
    input: &mut TextArea,
    dir: &Path,
    thread_commands: &[String],
    shell: &mut ShellComp,
) -> Result<Option<(super::Ctx, Vec<super::Entry>)>, bool> {
    let Some(ctx) = context(input) else { return Err(false) };

    shell.closed = None;
    shell.forced = Some(ctx.at);
    Ok(match shell.open(input, dir, thread_commands) {
        Some(rows) => Some(rows),
        // fish still at work: taken, its rows show when in (0 rows: the key goes on)
        None => return Err(!(ctx.before.is_empty() && ctx.word.is_empty()) && shell.fish),
    })
}

fn key_shell_comp(
    shell: &mut ShellComp,
    key: KeyEvent,
    input: &mut TextArea,
    dir: &Path,
    thread_commands: &[String],
) -> bool {
    if !key.modifiers.is_empty() && key.modifiers != KeyModifiers::SHIFT {
        return false;
    }

    let open = match shell.open(input, dir, thread_commands) {
        Some(rows) => Some(rows),
        // tab: open for this word
        None if key.code == KeyCode::Tab => match open_forced_completion(input, dir, thread_commands, shell) {
            Ok(rows) => rows,
            Err(taken) => return taken,
        },
        None => None,
    };

    let Some((ctx, entries)) = open else { return false };
    let count = entries.len();

    let show = |completion: &mut ShellComp, input: &mut TextArea| {
        let text = entries[completion.cursor].text.trim_end().to_string();

        completion.preview.show(input, ctx.at, &ctx.word, &text);
    };

    match (key.code, shell.active) {
        // passive: tab takes the 1 row, else makes the dropdown active on its 1st row
        (KeyCode::Tab, false) if count == 1 => shell.pick(input, &ctx, &entries[0]),
        (KeyCode::Tab, false) => {
            shell.active = true;
            shell.cursor = 0;
            show(shell, input);
        }
        (KeyCode::Up | KeyCode::BackTab, true) => {
            shell.cursor = (shell.cursor + count - 1) % count;
            show(shell, input);
        }
        (KeyCode::Down | KeyCode::Tab, true) => {
            shell.cursor = (shell.cursor + 1) % count;
            show(shell, input);
        }
        (KeyCode::PageUp | KeyCode::PageDown, true) => {
            let keys = crate::ui::list_nav::Keys::UnderInput;

            shell.cursor = crate::ui::list_nav::key(&key, shell.cursor, count, crate::ui::dropdown::MAX_ROWS, keys)
                .unwrap_or(shell.cursor);
            show(shell, input);
        }
        (KeyCode::Enter, true) => shell.pick(input, &ctx, &entries[shell.cursor]),
        (KeyCode::Esc, _) => {
            shell.preview.revert(input);
            shell.closed = Some(ctx.at);
        }
        // a name char: the typed word again (the filter), the char after it
        (KeyCode::Char(typed), true) if !typed.is_whitespace() && shell.preview.revert(input) => {
            return false;
        }
        _ => return false,
    }

    true
}
