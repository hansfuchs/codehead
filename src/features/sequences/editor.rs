use super::kind_fields::{kind_fields, store_kind_fields};
use super::{Edit, Editor, Focus, Gate, Node, SequencesTab, Step, TextArea, input, sequences, sequences::Kind};

impl SequencesTab {
    pub(super) fn open_step_editor(&mut self, step: &Step) {
        self.editor = Some(Editor {
            what: Edit::Step(step.name.clone()),
            node: Node::default(),
            fields: vec![
                (
                    "description",
                    input(true, "1 line: what the step does", &step.description),
                    false,
                ),
                ("done when", input(true, "exit criteria", &step.done), false),
                (
                    "needs",
                    input(
                        true,
                        "skill:<name>, mcp:<server>, harness:<name>",
                        &step.needs.join(", "),
                    ),
                    false,
                ),
                (
                    "text",
                    input(
                        false,
                        "the instruction the agent gets · #shortcuts expand at the step's start",
                        &step.text,
                    ),
                    false,
                ),
            ],
            field: 4,
            gate: step.gate,
            gate0: step.gate,
        });
        self.focus = Focus::Editor;
    }
    pub(super) fn open_node_editor(&mut self, i: usize) {
        let Some(sequence) = self.sequence.clone() else { return };
        let Some(node) = sequence.steps.get(i).cloned() else {
            return;
        };

        let resolved = sequences::resolve(&sequence, &self.lib)
            .get(i)
            .cloned()
            .unwrap_or_default();
        let shared = node.uses.clone().filter(|uses| self.lib.step(uses).is_some());

        let kind = node.kinds.kind_of();

        let mut fields = match &shared {
            _ if kind != Kind::Agent => vec![(
                "label",
                input(true, "short name", node.label.as_deref().unwrap_or_default()),
                false,
            )],
            Some(step_name) => shared_node_fields(&node, step_name, self),
            None => vec![
                (
                    "label",
                    input(true, "short name", node.label.as_deref().unwrap_or_default()),
                    false,
                ),
                (
                    "done when",
                    input(true, "exit criteria", node.done.as_deref().unwrap_or_default()),
                    false,
                ),
                (
                    "text",
                    input(
                        false,
                        "the instruction · #shortcuts expand at the step's start",
                        node.text.as_deref().unwrap_or_default(),
                    ),
                    false,
                ),
            ],
        };

        fields.splice(1..1, kind_fields(&node));
        let field = if kind == Kind::Agent { fields.len() - 1 } else { 1 };

        self.editor = Some(Editor {
            what: Edit::Node(i, shared),
            node,
            fields,
            field,
            gate: resolved.gate,
            gate0: resolved.gate,
        });
        self.focus = Focus::Editor;
    }

    /// ctrl+f: the open shared step as a one-off, what the owner typed stays in the fields.
    pub(super) fn fork_edited(&mut self) {
        let Some(old) = self.editor.take() else { return };

        if !node_of(&old, self).is_some_and(|i| self.fork(i)) {
            self.error.get_or_insert_with(|| MOVED.into());
            self.editor = Some(old);
            return;
        }

        let Some(editor) = self.editor.as_mut() else { return };

        editor.gate = old.gate;

        for (label, area, _) in old.fields.into_iter().filter(|(_, area, _)| area.edited()) {
            put_field(editor, label, area);
        }
    }

    /// The editor's inputs to disk. False: an error (the editor stays).
    pub(super) fn store_editor(&mut self) -> bool {
        store_editor_sequences_tab(self)
    }

    fn store_shared_step(&mut self, field_text: impl Fn(&str) -> String, step: Step) -> Option<bool> {
        let (done, text) = (
            field_text("done when").trim().to_string(),
            field_text("text").trim_end().to_string(),
        );
        if (step.done != done || step.text != text) && !save_shared_step_text(step, done, text, self) {
            return Some(false);
        }

        None
    }

    fn store_step_editor(&mut self, gate: bool, field_text: impl Fn(&str) -> String, name: &str) -> Option<bool> {
        let Some(old) = self.lib.step(name).cloned() else {
            return Some(true);
        };

        let new = Step {
            description: field_text("description").trim().to_string(),
            done: field_text("done when").trim().to_string(),
            needs: field_text("needs")
                .split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect(),
            text: field_text("text").trim_end().to_string(),
            gate,
            ..old.clone()
        };
        if new != old && !self.save_step(&new) {
            return Some(false);
        }

        None
    }
}

fn store_inline_step(field_text: impl Fn(&str) -> String, non_empty: impl Fn(&str) -> Option<String>, node: &mut Node) {
    node.done = non_empty(&field_text("done when"));
    node.text = Some(field_text("text").trim_end().to_string());
}

fn shared_node_fields(node: &Node, step_name: &str, tab: &mut SequencesTab) -> Vec<(&'static str, TextArea, bool)> {
    let step = tab.lib.step(step_name).cloned().unwrap_or_default();

    vec![
        (
            "label",
            input(
                true,
                "the step's name in this sequence (empty: the step name)",
                node.label.as_deref().unwrap_or_default(),
            ),
            false,
        ),
        (
            "note",
            input(
                false,
                "text for this sequence only, after the step's text",
                node.note.as_deref().unwrap_or_default(),
            ),
            false,
        ),
        ("done when", input(true, "exit criteria", &step.done), true),
        ("text", input(false, "the step's instruction", &step.text), true),
    ]
}

fn save_shared_step_text(mut step: Step, done: String, text: String, state: &mut SequencesTab) -> bool {
    step.done = done;
    step.text = text;
    state.save_step(&step)
}

const MOVED: &str = "this step changed on disk: 0 saved · esc, then open it again";

/// Where the step of EDITOR is now: steps can move while it is open. None: the step is another one.
fn node_of(editor: &Editor, state: &SequencesTab) -> Option<usize> {
    let Edit::Node(opened_at, _) = editor.what else {
        return None;
    };

    let steps = &state.sequence.as_ref()?.steps;
    if steps.get(opened_at) == Some(&editor.node) {
        return Some(opened_at);
    }

    steps.iter().position(|node| *node == editor.node)
}

fn put_field(editor: &mut Editor, label: &str, area: TextArea) {
    if let Some(field) = editor.fields.iter_mut().find(|(name, ..)| *name == label) {
        field.1 = area;
    }
}

fn non_empty(text: &str) -> Option<String> {
    Some(text.trim().to_string()).filter(|trimmed| !trimmed.is_empty())
}

fn store_editor_sequences_tab(state: &mut SequencesTab) -> bool {
    let Some(editor) = state.editor.as_ref() else {
        return true;
    };

    let texts: Vec<(&'static str, String)> = editor
        .fields
        .iter()
        .map(|(label, area, _)| (*label, area.text()))
        .collect();
    let (what, gate) = (editor.what.clone(), editor.gate);

    let field_text = |key: &str| {
        texts
            .iter()
            .find(|(label, _)| *label == key)
            .map_or_default(|(_, text)| text.clone())
    };

    match what {
        Edit::Step(name) => {
            if let Some(value) = state.store_step_editor(gate, field_text, &name) {
                return value;
            }
        }
        Edit::Node(_, shared) => {
            if state.sequence.is_none() {
                return true;
            }

            if let Some(step_name) = &shared
                && let Some(step) = state.lib.step(step_name).cloned()
                && let Some(value) = state.store_shared_step(field_text, step)
            {
                return value;
            }

            let lib_gate = shared
                .as_deref()
                .and_then(|step_name| state.lib.step(step_name))
                .is_some_and(|step| step.gate);

            let place = state.editor.as_ref().and_then(|editor| node_of(editor, state));

            let Some((i, node)) = place.and_then(|i| Some((i, state.sequence.as_mut()?.steps.get_mut(i)?))) else {
                state.fail(MOVED);
                return false;
            };

            let before = node.clone();

            node.label = non_empty(&field_text("label"));

            store_kind_fields(field_text, node);
            let agent = node.kinds.kind_of() == Kind::Agent;

            if agent && shared.is_some() {
                node.note = non_empty(&field_text("note"));
            } else if agent {
                store_inline_step(field_text, non_empty, node);
            }

            node.gate = gate_of(node.gate.take(), gate, lib_gate);

            if let Some(error) = new_error(state, i, before) {
                state.fail(error);
                return false;
            }

            return state.save_sequence();
        }
    }

    true
}

/// A node's gate: its outcome edges kept while on, 0 when it matches its library step (`lib_gate`).
fn gate_of(old: Option<Gate>, gate: bool, lib_gate: bool) -> Option<Gate> {
    match (old, gate) {
        (Some(Gate::Edges(edges)), true) => Some(Gate::Edges(edges)),
        (_, flag) if flag == lib_gate => None,
        (_, flag) => Some(Gate::Flag(flag)),
    }
}

/// The 1st error step I has now but not as BEFORE: then the step stays BEFORE, the editor keeps the text to fix.
fn new_error(state: &mut SequencesTab, i: usize, before: Node) -> Option<String> {
    let sequence = state.sequence.as_mut()?;

    let errors = |sequence: &sequences::Sequence| {
        sequences::resolve(sequence, &state.lib)
            .get(i)
            .map_or_default(|node| node.errors.clone())
    };

    let after = errors(sequence);
    let edited = std::mem::replace(&mut sequence.steps[i], before);
    let old = errors(sequence);
    let error = after.into_iter().find(|error| !old.contains(error));

    if error.is_none() {
        sequence.steps[i] = edited;
    }

    error
}
