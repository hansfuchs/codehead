use super::{Instant, KeyCode, KeyEvent, KeyModifiers, Op, Outcome, Pos, SAME_PRESS, TextArea, clip, keylog, line_mod};

impl TextArea {
    pub(super) fn key_at(&mut self, key: KeyEvent, now: Instant) -> Outcome {
        keylog(&key, now);
        let space = key.code == KeyCode::Char(' ') && key.modifiers.difference(KeyModifiers::SHIFT).is_empty();

        // the 2nd space as a key right after the burst: the 2 spaces are in already
        if space && self.period_undone.take().is_some_and(|last| now - last <= SAME_PRESS) {
            return Outcome::Handled;
        }

        self.period_undone = None;
        self.recent.push((now, key.code));

        if self.recent.len() > 5 {
            self.recent.remove(0);
        }

        let out = self.key_inner(key);

        if space {
            self.undo_auto_period(now);
        }

        out
    }

    pub(super) fn key_inner(&mut self, key: KeyEvent) -> Outcome {
        edit_key(key, self)
    }
}

fn cut_selection(input: &mut TextArea) {
    if let Some(text) = input.selected_text() {
        clip::copy(&text);
        input.snapshot(Op::Other);
        input.delete_selection();
    }
}

fn command_key(input: &mut TextArea, key: KeyEvent, character: char) -> Outcome {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let sup = key.modifiers.contains(KeyModifiers::SUPER);

    match character.to_ascii_lowercase() {
        'a' if shift || sup => input.select_all(),
        // ⌘← / ⌘→ in macOS terminals arrive as ctrl+a / ctrl+e (readline): row start / end
        'a' => input.line_edge(false, false),
        'c' => {
            if let Some(text) = input.selected_text() {
                clip::copy(&text);
            }
        }
        'x' => {
            cut_selection(input);
        }
        'v' => {
            if let Some(text) = clip::paste() {
                input.insert(&text);
            }
        }
        'z' if shift || character == 'Z' => input.restore(false),
        'z' => input.restore(true),
        'y' => input.restore(false),
        // readline keys: ctrl only (⌘ + these = 0 effect)
        'e' | 'w' | 'u' | 'k' | 'h' if !ctrl => return Outcome::Ignored,
        'e' => input.line_edge(true, false),
        // ctrl+⌫ in terminals without the kitty protocol: ^H
        'w' | 'h' => input.backspace(true),
        // ⌘⌫ in macOS terminals (ctrl+u, readline): delete to the start of the row; ctrl+k: to its end
        'u' => input.kill_to_edge(false),
        'k' => input.kill_to_edge(true),
        _ => return Outcome::Ignored,
    }

    Outcome::Handled
}

fn edit_key(key: KeyEvent, input: &mut TextArea) -> Outcome {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    // ⌘ (kitty protocol: super) = ctrl for the edit keys (undo, redo, all, copy, cut, paste)
    let sup = key.modifiers.contains(KeyModifiers::SUPER);
    let page = (input.area.height.max(2) - 1) as isize;

    if !matches!(
        key.code,
        KeyCode::Up | KeyCode::Down | KeyCode::PageUp | KeyCode::PageDown
    ) {
        input.want_x = None;
    }

    match key.code {
        KeyCode::Char(character) if ctrl || sup => return command_key(input, key, character),
        // macOS terminals send option+←/→ as ESC b / ESC f (meta), option+⌫ as ESC DEL, option+fn+⌫ as ESC d
        KeyCode::Char('b') if alt => input.move_to(input.word_left(input.cur), shift),
        KeyCode::Char('f') if alt => input.move_to(input.word_right(input.cur), shift),
        KeyCode::Char('d') if alt => input.delete(true),
        KeyCode::Char('B') if alt => input.move_to(input.word_left(input.cur), true),
        KeyCode::Char('F') if alt => input.move_to(input.word_right(input.cur), true),
        KeyCode::Char(' ') if !alt && input.indent_item() => {}
        KeyCode::Char(ch) if !alt => input.insert(&ch.to_string()),
        KeyCode::Enter if !input.single && !ctrl && !alt => input.newline(),
        KeyCode::Backspace | KeyCode::Delete | KeyCode::Left | KeyCode::Right => horizontal_key(key, input),
        KeyCode::Up if !input.single => input.vertical(-1, shift),
        KeyCode::Down if !input.single => input.vertical(1, shift),
        KeyCode::PageUp if !input.single => input.vertical(-page, shift),
        KeyCode::PageDown if !input.single => input.vertical(page, shift),
        KeyCode::Home if ctrl => input.move_to(Pos::default(), shift),
        KeyCode::End if ctrl => {
            let last = input.lines.len() - 1;

            input.move_to(
                Pos {
                    row: last,
                    col: input.lines[last].len(),
                },
                shift,
            );
        }
        KeyCode::Home => input.line_edge(false, shift),
        KeyCode::End => input.line_edge(true, shift),
        _ => return Outcome::Ignored,
    }

    Outcome::Handled
}

fn horizontal_key(key: KeyEvent, input: &mut TextArea) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
    let alt = key.modifiers.contains(KeyModifiers::ALT);
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);

    match key.code {
        // the row: ⌘ (kitty protocol: super), alt off macOS. ⌫: from the cursor to the row's
        // start, ←→: to the row's start / end
        KeyCode::Backspace if line_mod(key.modifiers) => input.kill_to_edge(false),
        KeyCode::Delete if line_mod(key.modifiers) => input.kill_to_edge(true),
        KeyCode::Left if line_mod(key.modifiers) => input.line_edge(false, shift),
        KeyCode::Right if line_mod(key.modifiers) => input.line_edge(true, shift),
        // the string: ctrl, ⌥ (= alt on macOS). ⌫: the string left of the cursor (in a path:
        // 1 segment), ←→: word jumps
        KeyCode::Backspace => input.backspace(ctrl || alt),
        KeyCode::Delete => input.delete(ctrl || alt),
        KeyCode::Left if ctrl || alt => input.move_to(input.word_left(input.cur), shift),
        KeyCode::Right if ctrl || alt => input.move_to(input.word_right(input.cur), shift),
        KeyCode::Left => match (shift, input.range()) {
            (false, Some((start, _))) => input.move_to(start, false),
            _ => input.move_to(input.left_of(input.cur), shift),
        },
        KeyCode::Right => match (shift, input.range()) {
            (false, Some((_, bytes))) => input.move_to(bytes, false),
            _ => input.move_to(input.right_of(input.cur), shift),
        },

        _ => {}
    }
}
