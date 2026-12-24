use super::{Ask, Focus, Gate, Layer, Loop, Out, Sequence, SequencesTab, Step, Sub, input, sequences};
use std::collections::BTreeMap;

impl SequencesTab {
    pub(super) fn out(&mut self) -> Out {
        match self.note.take() {
            Some(note) => Out::Toast(note),
            None => Out::None,
        }
    }
    pub(super) fn delete(&mut self) {
        delete_sequences_tab(self);
    }

    /// An edited built-in back to the built-in.
    pub(super) fn reset(&mut self) {
        reset_sequences_tab(self);
    }
    /// The sequence from the user layer to the repo (`.codehead/sequences`) and back.
    pub(super) fn move_layer(&mut self) {
        let Some(mut sequence) = self.sequence.clone() else {
            return;
        };

        if self.lib.repo.is_none() {
            return self.fail("0 repo here: start codehead in a repo for repo sequences");
        }

        let old = sequence.layer;

        sequence.layer = if old == Layer::Repo { Layer::User } else { Layer::Repo };

        let taken = [sequences::SEQUENCES, sequences::OLD_SEQUENCES]
            .iter()
            .filter_map(|kind| sequences::dir_of(sequence.layer, kind, self.lib.repo.as_deref()))
            .any(|dir| dir.join(format!("{}.toml", sequence.slug)).exists());
        if taken {
            return self.fail(format!(
                "{} sequences have {}.toml already: delete one of the two first",
                sequence.layer.label(),
                sequence.slug
            ));
        }

        if let Err(error) = self.lib.save_sequence(&sequence) {
            return self.fail(error);
        }

        if old != Layer::Builtin {
            let _ = self.lib.remove_sequence_file(&sequence.slug, old);
        }

        self.note = Some(format!("{} → {} sequences", sequence.name, sequence.layer.label()));
        self.sequence = Some(sequence);
        self.reload();
    }
    pub(super) fn move_node(&mut self, delta: isize) {
        let Some(sequence) = self.sequence.as_mut() else { return };
        let to = self.node as isize + delta;
        if to < 0 || to as usize >= sequence.steps.len() {
            return;
        }

        // keep the ids of the moved nodes (loops and outcomes point to ids)
        let ids = sequences::node_ids(sequence);

        for (i, node) in sequence.steps.iter_mut().enumerate() {
            pin_node_id(&ids, i, node);
        }

        sequence.steps.swap(self.node, to as usize);
        self.node = to as usize;
        self.save_sequence();
    }
    pub(super) fn apply_ask(&mut self, what: &Ask, value: &str) -> Result<(), String> {
        apply_ask_sequences_tab(self, what, value)
    }
}

fn pin_node_id(ids: &[String], i: usize, node: &mut sequences::Node) {
    if node.id.is_none() && node.uses.is_none() {
        node.id = Some(ids[i].clone());
    }
}

fn add_outcome(value: &str, to_id: String, node: &mut sequences::Node) {
    let mut edges = match node.gate.take() {
        Some(Gate::Edges(edges)) => edges,
        _ => BTreeMap::default(),
    };

    edges.insert(value.to_string(), to_id);
    node.gate = Some(Gate::Edges(edges));
}

/// An id for node I (set when it has none): loops and outcomes point to it.
fn id_of(i: usize, tab: &mut SequencesTab) -> String {
    let Some(sequence) = tab.sequence.as_mut() else {
        return String::new();
    };

    let ids = sequences::node_ids(sequence);
    let (Some(node), Some(id)) = (sequence.steps.get_mut(i), ids.get(i)) else {
        return String::new();
    };

    if node.id.is_none() && node.uses.as_deref() != Some(id.as_str()) {
        node.id = Some(id.clone());
    }

    id.clone()
}

fn rename_sequence(value: &str, tab: &mut SequencesTab) -> Result<(), String> {
    if let Some(sequence) = tab.sequence.as_mut() {
        sequence.name = value.to_string();
    }

    tab.store_sequence()?;
    tab.filter.clear();

    // the list is sorted by name: the cursor follows
    let slug = tab.sequence.as_ref().map(|sequence| sequence.slug.clone());

    tab.at = tab
        .list()
        .iter()
        .position(|&i| Some(&tab.lib.sequences[i].slug) == slug.as_ref())
        .unwrap_or(0);

    Ok(())
}

fn set_loop_until(value: &str, from: usize, to: usize, tab: &mut SequencesTab) -> Result<(), String> {
    let to_id = id_of(to, tab);

    if let Some(node) = tab.sequence.as_mut().and_then(|sequence| sequence.steps.get_mut(from)) {
        node.loops = Some(Loop {
            to: to_id,
            until: value.to_string(),
            max: 3,
        });
    }

    tab.store_sequence()
}

fn note_step_deleted(step: &Step, count: usize, tab: &mut SequencesTab) {
    tab.note = Some(format!(
        "step {} deleted · its text stays as a one-off in {}",
        step.name,
        crate::domain::naming::counted(count, "sequence")
    ));
}

fn delete_sequences_tab(state: &mut SequencesTab) {
    match state.sub {
        Sub::Sequences => {
            let Some(sequence) = state.sequence.clone() else { return };
            if sequence.layer == Layer::Builtin {
                return state.fail("a built-in sequence stays: edit it (a user copy), or duplicate it");
            }

            if let Err(error) = state.lib.remove_sequence_file(&sequence.slug, sequence.layer) {
                return state.fail(error);
            }

            state.note = Some(if sequence.edited {
                format!("{}: back to the built-in", sequence.name)
            } else {
                format!("sequence {} deleted", sequence.name)
            });
        }
        Sub::Steps => {
            let Some(step) = state.cur_step().cloned() else { return };
            if step.edited {
                return state.fail("an edited built-in: ctrl+d resets it");
            }

            match state.lib.delete_step(&step.name) {
                Ok(count) => {
                    note_step_deleted(&step, count, state);
                }
                Err(error) => return state.fail(error),
            }
        }
    }

    state.error = None;
    state.reload();
}

fn reset_sequences_tab(state: &mut SequencesTab) {
    let (name, layer, edited) = match state.sub {
        Sub::Sequences => match &state.sequence {
            Some(sequence) => (sequence.slug.clone(), sequence.layer, sequence.edited),
            None => return,
        },
        Sub::Steps => match state.cur_step() {
            Some(step) => (step.name.clone(), step.layer, step.edited),
            None => return,
        },
    };
    if !edited {
        return state.fail("0 edits to reset: only an edited built-in resets");
    }

    let result = if state.sub == Sub::Sequences {
        state.lib.remove_sequence_file(&name, layer)
    } else {
        state.lib.remove_step_file(&name, layer)
    };

    match result {
        Ok(()) => state.note = Some(format!("{name}: back to the built-in")),
        Err(error) => return state.fail(error),
    }

    state.sequence = None;
    state.reload();
}

/// Rename the current step to VALUE: every sequence that uses it follows.
fn rename_step(state: &mut SequencesTab, value: &str) -> Result<(), String> {
    let Some(step) = state.cur_step().cloned() else {
        return Ok(());
    };

    let new = sequences::slug(value);

    state.lib.rename_step(&step.name, &new)?;
    state.reload();
    state.at = state
        .list()
        .iter()
        .position(|&i| state.lib.steps[i].name == new)
        .unwrap_or(0);
    state.note = Some(format!("step {} → {new}: every sequence follows", step.name));

    Ok(())
}

fn apply_ask_sequences_tab(state: &mut SequencesTab, what: &Ask, value: &str) -> Result<(), String> {
    match what {
        Ask::NewSequence | Ask::DuplicateSequence => create_sequence(state, what, value)?,
        Ask::RenameSequence => rename_sequence(value, state)?,
        Ask::NewStep | Ask::DuplicateStep => create_step(state, what, value)?,
        Ask::RenameStep => rename_step(state, value)?,
        Ask::Promote(i) => promote_node(state, *i, value)?,
        Ask::LoopUntil(from, to) => set_loop_until(value, *from, *to, state)?,
        Ask::Outcome(from, to) => {
            if !sequences::valid_name(value) {
                return Err("label: letters, digits, - and _".into());
            }

            let to_id = id_of(*to, state);

            if let Some(node) = state
                .sequence
                .as_mut()
                .and_then(|sequence| sequence.steps.get_mut(*from))
            {
                add_outcome(value, to_id, node);
            }

            state.store_sequence()?;
        }
    }

    Ok(())
}

/// One-off node I as step VALUE, its sequence uses it.
fn promote_node(state: &mut SequencesTab, i: usize, value: &str) -> Result<(), String> {
    let name = sequences::slug(value);
    if state.lib.step(&name).is_some() {
        return Err(format!("step {name} exists already"));
    }

    let Some(node) = state.sequence.as_mut().and_then(|sequence| sequence.steps.get_mut(i)) else {
        return Ok(());
    };

    let (step, promoted) = sequences::promote(node, &name);

    *node = promoted;
    state.lib.save_step(&step)?;

    if let Err(error) = state.store_sequence() {
        let _ = state.lib.remove_step_file(&name, step.layer);

        return Err(error);
    }

    state.note = Some(format!("step {name} saved: a for it in any sequence"));

    Ok(())
}

fn create_sequence(state: &mut SequencesTab, what: &Ask, value: &str) -> Result<(), String> {
    let slug = state.lib.free_sequence_slug(&sequences::slug(value));

    let mut sequence = match what {
        Ask::DuplicateSequence => state.sequence.clone().unwrap_or_default(),
        _ => Sequence::default(),
    };

    sequence.slug.clone_from(&slug);
    sequence.name = value.to_string();

    sequence.layer = if sequence.layer == Layer::Repo {
        Layer::Repo
    } else {
        Layer::User
    };

    sequence.edited = false;
    state.lib.save_sequence(&sequence)?;
    state.filter.clear();
    state.reload();
    state.at = state
        .list()
        .iter()
        .position(|&i| state.lib.sequences[i].slug == slug)
        .unwrap_or(0);
    state.load_sequence();
    state.focus = Focus::Rail;

    if sequence.steps.is_empty() {
        state.picker = Some((input(true, "step name, or text of a one-off step", ""), 0));
    }

    Ok(())
}

fn create_step(state: &mut SequencesTab, what: &Ask, value: &str) -> Result<(), String> {
    let name = sequences::slug(value);
    if state.lib.step(&name).is_some() {
        return Err(format!("step {name} exists already"));
    }

    let mut step = match what {
        Ask::DuplicateStep => state.cur_step().cloned().unwrap_or_default(),
        _ => Step::default(),
    };

    step.name.clone_from(&name);
    step.layer = Layer::User;
    step.edited = false;
    state.lib.save_step(&step)?;
    state.filter.clear();
    state.reload();
    state.at = state
        .list()
        .iter()
        .position(|&i| state.lib.steps[i].name == name)
        .unwrap_or(0);

    if let Some(step) = state.lib.step(&name).cloned() {
        state.open_step_editor(&step);
    }

    Ok(())
}
