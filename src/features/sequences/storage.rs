use super::{Library, SequencesTab, Step, sequences};

impl SequencesTab {
    pub(super) fn fail(&mut self, error: impl Into<String>) {
        self.error = Some(error.into());
    }
    /// The open sequence to disk (a built-in: a user file over it), the library read again.
    /// False: 0 saved, the error shows, the rail is back to what the file holds.
    pub(super) fn save_sequence(&mut self) -> bool {
        match self.store_sequence() {
            Ok(()) => true,
            Err(error) => {
                self.fail(error);
                false
            }
        }
    }

    pub(super) fn store_sequence(&mut self) -> Result<(), String> {
        let sequence = self.sequence.clone().ok_or("0 sequence open")?;
        let slug = sequence.slug.as_str();
        let on_disk = Library::load(self.dir.as_deref());

        // the owner's editor or an agent wrote the file: a save would drop that text
        if on_disk.sequence(slug) != self.lib.sequence(slug) {
            self.lib = on_disk;
            self.show_saved(slug);
            return Err(format!("{slug}.toml changed on disk: read again, 0 saved"));
        }

        let moved = self.lib.save_sequence(&sequence).map_err(|error| {
            self.show_saved(slug);
            format!("save: {error}")
        })?;

        self.error = None;
        self.lib = Library::load(self.dir.as_deref());
        self.show_saved(slug);

        if moved.is_some() {
            self.note = Some(format!("{slug}.toml moved from flows/ to sequences/"));
        }

        Ok(())
    }

    /// Sequence SLUG on the rail as the library has it, the cursor on one of its steps.
    pub(super) fn show_saved(&mut self, slug: &str) {
        if let Some(saved) = self.lib.sequences.iter().find(|sequence| sequence.slug == slug) {
            self.sequence = Some(saved.clone());
        }

        let count = self.sequence.as_ref().map_or(0, |sequence| sequence.steps.len());

        self.node = self.node.min(count.saturating_sub(1));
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
    /// False: 0 saved, the error shows.
    pub(super) fn fork(&mut self, i: usize) -> bool {
        let Some(node) = self
            .sequence
            .as_ref()
            .and_then(|sequence| sequence.steps.get(i))
            .cloned()
        else {
            return false;
        };
        let Some(step) = node
            .uses
            .as_deref()
            .and_then(|step_name| self.lib.step(step_name))
            .cloned()
        else {
            return false;
        };

        if let Some(sequence) = self.sequence.as_mut() {
            sequence.steps[i] = sequences::inline(&node, &step);
        }

        if !self.save_sequence() {
            return false;
        }

        self.note = Some(format!("{}: a one-off of this sequence now", step.name));
        self.open_node_editor(i);

        true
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

fn reload_after_step_save(tab: &mut SequencesTab) -> bool {
    tab.lib = Library::load(tab.dir.as_deref());

    if let Some(slug) = tab.sequence.as_ref().map(|sequence| sequence.slug.clone()) {
        tab.show_saved(&slug);
    }

    true
}
