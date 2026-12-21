use super::{Library, Sequence, SequencesTab, Step, sequences};

impl SequencesTab {
    pub(super) fn fail(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }
    /// The open sequence to disk (a built-in: a user file over it), the library read again.
    pub(super) fn save_sequence(&mut self) {
        let Some(sequence) = self.sequence.clone() else { return };

        match self.lib.save_sequence(&sequence) {
            Ok(moved) => {
                reload_after_sequence_save(&sequence, self);
                self.note = moved
                    .map(|_| format!("{}.toml moved from flows/ to sequences/", sequence.slug))
                    .or(self.note.take());
            }
            Err(error) => self.fail(format!("save: {error}")),
        }
    }

    pub(super) fn save_step(&mut self, step: &Step) -> bool {
        match self.lib.save_step(step) {
            Ok(_) => reload_after_step_save(self),
            Err(error) => {
                self.fail(format!("save: {error}"));
                false
            }
        }
    }

    /// The shared step of node I as a one-off of this sequence (its text copied in).
    pub(super) fn fork(&mut self, i: usize) {
        let Some(node) = self
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.steps.get(i))
            .cloned()
        else {
            return;
        };
        let Some(step) = node
            .uses
            .as_deref()
            .and_then(|step_name| self.lib.step(step_name))
            .cloned()
        else {
            return;
        };

        if let Some(sequence) = self.sequence.as_mut() {
            sequence.steps[i] = sequences::inline(&node, &step);
        }

        self.save_sequence();
        self.note = Some(format!("{}: a one-off of this sequence now", step.name));
        self.open_node_editor(i);
    }
    pub(crate) fn paste(&mut self, text: &str) {
        if self.filtering {
            self.filter.push_str(&text.replace(['\n', '\r'], " "));
            self.at = 0;
            self.load_sequence();
        } else if let Some((_, answer)) = self.ask.as_mut() {
            answer.insert(text);
        } else if let Some((query, _)) = self.picker.as_mut() {
            query.insert(text);
        } else if let Some(editor) = self.editor.as_mut() {
            editor.fields[editor.field].1.insert(text);
        }
    }
}

fn reload_after_sequence_save(sequence: &Sequence, tab: &mut SequencesTab) {
    tab.error = None;
    tab.lib = Library::load(tab.dir.as_deref());

    if let Some(saved) = tab.lib.sequences.iter().find(|x| x.slug == sequence.slug).cloned() {
        tab.sequence = Some(saved);
    }
}

fn reload_after_step_save(tab: &mut SequencesTab) -> bool {
    tab.lib = Library::load(tab.dir.as_deref());

    if let Some(reloaded) = tab
        .sequence
        .as_ref()
        .and_then(|sequence| tab.lib.sequences.iter().find(|x| x.slug == sequence.slug))
        .cloned()
    {
        tab.sequence = Some(reloaded);
    }

    true
}
