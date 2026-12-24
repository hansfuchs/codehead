//! Edits of the open sequence's steps from the rail: add, delete, gate, loop.

use super::{
    Ask, Gate, KeyCode, KeyEvent, Layer, Node, PickRow, Sequence, SequencesTab, Step, Target, TextArea, input,
    sequences,
};

pub(super) fn toggle_gate(sequence: &Sequence, tab: &mut SequencesTab) {
    let lib_gate = sequence.steps[tab.node]
        .uses
        .as_deref()
        .and_then(|step_name| tab.lib.step(step_name))
        .is_some_and(|step| step.gate);

    if let Some(node) = tab
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.steps.get_mut(tab.node))
    {
        flip_gate(lib_gate, node);
    }

    tab.save_sequence();
}

pub(super) fn flip_gate(lib_gate: bool, node: &mut Node) {
    let on = match &node.gate {
        Some(Gate::Flag(flag)) => *flag,
        Some(Gate::Edges(_)) => true,
        None => lib_gate,
    };

    node.gate = if on {
        if lib_gate { Some(Gate::Flag(false)) } else { None }
    } else if lib_gate {
        None
    } else {
        Some(Gate::Flag(true))
    };
}

pub(super) fn add_picked_step(query: TextArea, cur: usize, rows: &[PickRow], tab: &mut SequencesTab) {
    let Some(row) = rows.get(cur).cloned() else {
        tab.picker = Some((query, cur));
        return;
    };

    let at = match tab.sequence.as_ref() {
        Some(sequence) if sequence.steps.is_empty() => 0,
        Some(_) => tab.node + 1,
        None => return,
    };

    let node = match &row {
        PickRow::Kind(kind) => {
            let Some(sequence) = tab.sequence.as_mut() else { return };

            match sequences::kind_node(*kind, sequence, &tab.lib, at) {
                Ok(node) => node,
                Err(why) => {
                    tab.picker = Some((query, cur));
                    tab.fail(why);
                    return;
                }
            }
        }
        PickRow::Step(name) => Node {
            uses: Some(name.clone()),
            ..Default::default()
        },
        PickRow::OneOff(text) => Node {
            text: Some(text.clone()),
            ..Default::default()
        },
        PickRow::NewStep(name) => {
            let step = Step {
                name: name.clone(),
                text: query.text().trim().to_string(),
                layer: Layer::User,
                ..Default::default()
            };

            if !tab.save_step(&step) {
                tab.picker = Some((query, cur));
                return;
            }

            Node {
                uses: Some(name.clone()),
                ..Default::default()
            }
        }
    };

    if let Some(sequence) = tab.sequence.as_mut() {
        sequence.steps.insert(at, node);
    }

    tab.node = at;

    if !tab.save_sequence() {
        tab.picker = Some((query, cur));
        return;
    }

    // a new text: straight into its editor
    if matches!(row, PickRow::OneOff(_) | PickRow::NewStep(_)) {
        tab.open_node_editor(at);
    }
}

pub(super) fn change_loop_max(key: KeyEvent, tab: &mut SequencesTab) {
    let delta: i64 = if key.code == KeyCode::Char('+') { 1 } else { -1 };

    if let Some(loops) = tab
        .sequence
        .as_mut()
        .and_then(|sequence| sequence.steps.get_mut(tab.node))
        .and_then(|node| node.loops.as_mut())
    {
        loops.max = (i64::from(loops.max) + delta).clamp(1, 99) as u32;
        tab.save_sequence();
    }
}

pub(super) fn delete_node(count: usize, tab: &mut SequencesTab) {
    if !tab.armed {
        tab.armed = true;
        return;
    }

    tab.armed = false;

    if let Some(sequence) = tab.sequence.as_mut() {
        sequence.steps.remove(tab.node);
    }

    tab.node = tab.node.min(count.saturating_sub(2));
    tab.save_sequence();
}

pub(super) fn toggle_loop(sequence: &Sequence, node_count: usize, tab: &mut SequencesTab) {
    if sequence.steps.get(tab.node).is_some_and(|node| node.loops.is_some()) {
        if let Some(node) = tab
            .sequence
            .as_mut()
            .and_then(|sequence| sequence.steps.get_mut(tab.node))
        {
            node.loops = None;
        }

        tab.save_sequence();
    } else if node_count > 0 {
        tab.target = Some(Target::Loop(tab.node));
    }
}

pub(super) fn configure_loop_target(state: &mut SequencesTab, from: usize) {
    if state.node > from {
        state.node = from;
        state.fail("a loop goes back: pick this step or one above it");
        return;
    }

    let to = state.node;

    state.node = from;
    state.ask = Some((
        Ask::LoopUntil(from, to),
        input(true, "until: the condition that ends the loop", ""),
    ));
}
