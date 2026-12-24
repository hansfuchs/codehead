use super::rail_edits::{
    add_picked_step, change_loop_max, configure_loop_target, delete_node, toggle_gate, toggle_loop,
};
use super::{
    Ask, Edit, Focus, Gate, KeyCode, KeyEvent, KeyModifiers, Out, Outcome, SequencesTab, Sub, Target, input, sequences,
};

impl SequencesTab {
    pub(super) fn list_key(&mut self, key: KeyEvent) -> Out {
        list_key_sequences_tab(self, key)
    }

    fn toggle_sub(&mut self) {
        self.sub = if self.sub == Sub::Sequences {
            Sub::Steps
        } else {
            Sub::Sequences
        };

        self.at = 0;
        self.filter.clear();
        self.reload();
    }

    pub(super) fn rail_key(&mut self, key: KeyEvent) {
        if refuses_kind_edit(self, key) {
            return;
        }

        rail_key_sequences_tab(self, key);
    }

    pub(super) fn target_key(&mut self, key: KeyEvent, target: Target) {
        target_key_sequences_tab(self, key, target);
    }

    pub(super) fn ask_key(&mut self, key: KeyEvent) {
        ask_key_sequences_tab(self, key);
    }

    pub(super) fn picker_key(&mut self, key: KeyEvent) {
        picker_key_sequences_tab(self, key);
    }

    pub(super) fn editor_key(&mut self, key: KeyEvent) {
        editor_key_sequences_tab(self, key);
    }
}

/// Gate, loop, outcome and save-as-step keys shape agent steps: on another kind they say what edits it.
fn refuses_kind_edit(tab: &mut SequencesTab, key: KeyEvent) -> bool {
    let edits = matches!(key.code, KeyCode::Char('g' | 'L' | 'l' | 'o' | 'O' | '+' | '-' | 's'));
    let kind = tab
        .sequence
        .as_ref()
        .and_then(|sequence| sequence.steps.get(tab.node))
        .map_or(sequences::Kind::Agent, |node| node.kinds.kind_of());
    if !edits || kind == sequences::Kind::Agent {
        return false;
    }

    tab.fail(format!(
        "{} step: enter edits its fields (this key shapes agent steps)",
        kind.named()
    ));
    true
}

fn leave_editor(tab: &mut SequencesTab) {
    tab.focus = if tab.sub == Sub::Sequences {
        Focus::Rail
    } else {
        Focus::List
    }
}

fn ask_duplicate(tab: &mut SequencesTab) {
    let base = match tab.sub {
        Sub::Sequences => tab.sequence.as_ref().map(|sequence| format!("{} copy", sequence.name)),
        Sub::Steps => tab
            .cur_step()
            .map(|step| tab.lib.free_step_name(&format!("{}-copy", step.name))),
    };

    if let Some(name) = base {
        tab.ask = Some((
            if tab.sub == Sub::Sequences {
                Ask::DuplicateSequence
            } else {
                Ask::DuplicateStep
            },
            input(true, "name", &name),
        ));
    }
}

fn ask_new(tab: &mut SequencesTab) {
    tab.ask = Some((
        if tab.sub == Sub::Sequences {
            Ask::NewSequence
        } else {
            Ask::NewStep
        },
        input(true, "name", ""),
    ));
}

fn list_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent) -> Out {
    let count = state.list().len();

    match key.code {
        _ if crate::ui::textarea::is_filter_key(&key) => state.filtering = true,
        KeyCode::Up | KeyCode::Char('k') if state.at == 0 => return Out::Up,
        KeyCode::Up | KeyCode::Char('k') => {
            state.at -= 1;
            state.load_sequence();
        }
        KeyCode::Down | KeyCode::Char('j') => {
            state.at = (state.at + 1).min(count.saturating_sub(1));
            state.load_sequence();
        }
        KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {
            state.toggle_sub();
        }
        KeyCode::Enter => match state.sub {
            Sub::Sequences if state.sequence.is_some() => {
                state.focus = Focus::Rail;
                state.node = 0;
            }
            Sub::Steps => {
                edit_current_step(state);
            }
            Sub::Sequences => {}
        },
        KeyCode::Char('n') => {
            ask_new(state);
        }
        KeyCode::Char('D') => {
            ask_duplicate(state);
        }
        KeyCode::Char('R') => {
            ask_rename(state);
        }
        // ctrl+d ctrl+d: an edited built-in back to its default (as ctrl+d in settings)
        KeyCode::Char('d') if key.modifiers.contains(KeyModifiers::CONTROL) => {
            if !state.reset_armed {
                state.reset_armed = true;
                state.note = Some("ctrl+d again: back to the built-in (your edits go)".into());
                return state.out();
            }

            state.reset_armed = false;
            state.reset();
        }
        KeyCode::Char('d') | KeyCode::Delete => {
            if let Some(value) = arm_or_delete(state) {
                return value;
            }
        }
        // r: read the sequence and step files again, as on every screen
        KeyCode::Char('r') => {
            state.reload();
            state.note = Some("sequences: read again".into());
        }
        KeyCode::Char('m') if state.sub == Sub::Sequences => state.move_layer(),
        _ => {}
    }

    state.out()
}

fn arm_or_delete(state: &mut SequencesTab) -> Option<Out> {
    if !state.armed {
        state.armed = true;
        return Some(Out::None);
    }

    state.armed = false;
    state.delete();

    None
}

fn edit_current_step(state: &mut SequencesTab) {
    if let Some(step) = state.cur_step().cloned() {
        state.open_step_editor(&step);
    }
}

fn ask_rename(state: &mut SequencesTab) {
    let name = match state.sub {
        Sub::Sequences => state.sequence.as_ref().map(|sequence| sequence.name.clone()),
        Sub::Steps => state.cur_step().map(|step| step.name.clone()),
    };

    if let Some(name) = name {
        rename_current_item(state, &name);
    }
}

fn rail_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent) {
    let Some(sequence) = state.sequence.clone() else {
        state.focus = Focus::List;
        return;
    };

    let count = sequence.steps.len();
    let shift = key.modifiers.contains(KeyModifiers::SHIFT);
    let alt = key.modifiers.contains(KeyModifiers::ALT);

    match key.code {
        KeyCode::Esc | KeyCode::Left => state.focus = Focus::List,
        KeyCode::Up | KeyCode::Char('k') if alt => state.move_node(-1),
        KeyCode::Down | KeyCode::Char('j') if alt => state.move_node(1),
        KeyCode::Char('K') => state.move_node(-1),
        KeyCode::Char('J') => state.move_node(1),
        KeyCode::Up | KeyCode::Char('k') => state.node = state.node.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => state.node = (state.node + 1).min(count.saturating_sub(1)),
        KeyCode::Char('a' | 'n') => {
            state.picker = Some((input(true, "step name, or text of a one-off step", ""), 0));
        }
        KeyCode::Enter | KeyCode::Char('e') if count > 0 => state.open_node_editor(state.node),
        KeyCode::Char('d') | KeyCode::Delete if count > 0 => {
            delete_node(count, state);
        }
        KeyCode::Char('g') if count > 0 => {
            toggle_gate(&sequence, state);
        }
        KeyCode::Char('L' | 'l') if count > 0 && (!shift || key.code == KeyCode::Char('L')) => {
            // a loop there: it goes; else pick its target
            toggle_loop(&sequence, count, state);
        }
        KeyCode::Char('o') if count > 0 => state.target = Some(Target::Outcome(state.node)),
        KeyCode::Char('O') if count > 0 => {
            if let Some(node) = state
                .sequence
                .as_mut()
                .and_then(|sequence| sequence.steps.get_mut(state.node))
                && matches!(node.gate, Some(Gate::Edges(_)))
            {
                node.gate = Some(Gate::Flag(true));
                state.save_sequence();
            }
        }
        KeyCode::Char('+' | '-') if count > 0 => {
            change_loop_max(key, state);
        }
        KeyCode::Char('s') if count > 0 => {
            if sequence.steps[state.node].uses.is_some() {
                return state.fail("a shared step already");
            }

            let base = state
                .lib
                .free_step_name(&sequences::slug(&sequences::node_title(&sequence.steps[state.node])));

            state.ask = Some((Ask::Promote(state.node), input(true, "step name", &base)));
        }
        _ => {}
    }
}

fn target_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent, target: Target) {
    let count = state.sequence.as_ref().map_or(0, |sequence| sequence.steps.len());

    match key.code {
        KeyCode::Esc => {
            let (Target::Loop(i) | Target::Outcome(i)) = target;

            state.node = i;
            state.target = None;
        }
        KeyCode::Up | KeyCode::Char('k') => state.node = state.node.saturating_sub(1),
        KeyCode::Down | KeyCode::Char('j') => state.node = (state.node + 1).min(count.saturating_sub(1)),
        KeyCode::Enter => {
            state.target = None;

            match target {
                Target::Loop(from) => configure_loop_target(state, from),
                Target::Outcome(from) => {
                    let to = state.node;

                    state.node = from;
                    state.ask = Some((
                        Ask::Outcome(from, to),
                        input(true, "outcome label, e.g. changes", "changes"),
                    ));
                }
            }
        }
        _ => {}
    }
}

fn ask_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent) {
    let Some((what, mut answer)) = state.ask.take() else {
        return;
    };

    match key.code {
        KeyCode::Esc => {
            state.error = None;
        }
        KeyCode::Enter => {
            let value = answer.text().trim().to_string();

            if value.is_empty() && !matches!(what, Ask::LoopUntil(..)) {
                state.ask = Some((what, answer));
                return state.fail("empty");
            }

            let steps = |tab: &SequencesTab| tab.sequence.as_ref().map(sequences::node_ids);
            let before = steps(state);

            if let Err(error) = state.apply_ask(&what, &value) {
                // the question names its steps by number: other steps now, another question
                state.ask = (steps(state) == before).then_some((what, answer));

                return state.fail(error);
            }

            state.error = None;
        }
        _ => {
            answer.key(key);
            state.ask = Some((what, answer));
        }
    }
}

fn picker_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent) {
    let Some((mut query, mut cur)) = state.picker.take() else {
        return;
    };

    let rows = state.pick_rows(&query.text());

    match key.code {
        KeyCode::Esc => return,
        KeyCode::Up => cur = cur.saturating_sub(1),
        KeyCode::Down => cur = (cur + 1).min(rows.len().saturating_sub(1)),
        KeyCode::Enter | KeyCode::Tab => {
            add_picked_step(query, cur, &rows, state);
            return;
        }
        _ => {
            query.key(key);
            cur = 0;
        }
    }

    state.picker = Some((query, cur));
}

fn editor_key_sequences_tab(state: &mut SequencesTab, key: KeyEvent) {
    let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);

    let back = |tab: &mut SequencesTab| {
        leave_editor(tab);
    };

    // the `#` dropdown of the field
    if let Some(editor) = state.editor.as_mut() {
        let field = &mut editor.fields[editor.field].1;
        if state.shortcuts.key(key, field) {
            return;
        }
    }

    let Some(editor) = state.editor.as_mut() else {
        return back(state);
    };

    let count = editor.fields.len();

    match key.code {
        // esc: closes without a save; edits only on a 2nd esc (ctrl+s saves)
        KeyCode::Esc => {
            let dirty = editor.gate != editor.gate0 || editor.fields.iter().any(|(_, field, _)| field.edited());

            if !crate::ui::textarea::esc_drops(&mut state.esc_at, dirty) {
                state.note = Some("esc again: drop the edits · ctrl+s: save".into());
                return;
            }

            state.editor = None;
            state.shortcuts.hide();
            back(state);
        }
        KeyCode::Char('s') if ctrl => {
            if state.store_editor() {
                state.editor = None;
                back(state);
            }
        }
        KeyCode::Char('g') if ctrl => editor.gate = !editor.gate,
        KeyCode::Char('f') if ctrl => {
            if matches!(editor.what, Edit::Node(_, Some(_))) {
                state.fork_edited();
            }
        }
        KeyCode::Down if editor.fields[editor.field].1.on_last_row() => editor.field = (editor.field + 1) % count,
        KeyCode::Up if editor.fields[editor.field].1.on_first_row() => editor.field = editor.field.saturating_sub(1),
        _ => edit_field_key(editor, key, count),
    }
}

fn rename_current_item(state: &mut SequencesTab, name: &str) {
    let action = match state.sub {
        Sub::Sequences => Ask::RenameSequence,
        Sub::Steps => Ask::RenameStep,
    };

    state.ask = Some((action, input(true, "name", name)));
}
fn edit_field_key(editor: &mut super::Editor, key: KeyEvent, count: usize) {
    let field = &mut editor.fields[editor.field].1;

    if matches!(field.key(key), Outcome::Handled) || key.code != KeyCode::Enter {
        return;
    }

    if field.is_single() {
        editor.field = (editor.field + 1) % count;
    } else {
        field.newline();
    }
}
