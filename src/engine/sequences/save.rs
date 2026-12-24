//! Edits of the library: write, remove and rename step and sequence files.

use std::path::{Path, PathBuf};

use super::{
    Layer, Library, OLD_SEQUENCES, SEQUENCES, Sequence, Step, dir_of, inline, node_ids, parse_sequence,
    render_sequence, render_step, valid_name,
};

impl Library {
    /// The layer an edit of LAYER writes to: built-in → user.
    fn write_layer(layer: Layer) -> Layer {
        if layer == Layer::Repo { Layer::Repo } else { Layer::User }
    }

    /// Write STEP into its layer (built-in → user).
    pub(crate) fn save_step(&self, step: &Step) -> Result<PathBuf, String> {
        if !valid_name(&step.name) {
            return Err(format!("step name {:?}: letters, digits, - and _ only", step.name));
        }

        let dir =
            dir_of(Self::write_layer(step.layer), "steps", self.repo.as_deref()).ok_or("0 repo for a repo step")?;

        std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = dir.join(format!("{}.md", step.name));

        crate::engine::write_atomic(&path, render_step(step).as_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;

        Ok(path)
    }

    /// Writes SEQUENCE to its layer's `sequences` dir. Ok(Some(old file)): moved out of the old `flows` dir.
    pub(crate) fn save_sequence(&self, sequence: &Sequence) -> Result<Option<PathBuf>, String> {
        if !valid_name(&sequence.slug) {
            return Err(format!(
                "sequence file name {:?}: letters, digits, - and _ only",
                sequence.slug
            ));
        }

        let layer = Self::write_layer(sequence.layer);
        let dir = dir_of(layer, SEQUENCES, self.repo.as_deref()).ok_or("0 repo for a repo sequence")?;

        std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
        let path = dir.join(format!("{}.toml", sequence.slug));
        let old =
            dir_of(layer, OLD_SEQUENCES, self.repo.as_deref()).map(|old| old.join(format!("{}.toml", sequence.slug)));

        for file in [Some(&path), old.as_ref()].into_iter().flatten() {
            check_readable(&sequence.slug, file)?;
        }

        crate::engine::write_atomic(&path, render_sequence(sequence)?.as_bytes())
            .map_err(|error| format!("{}: {error}", path.display()))?;

        // the first save moves the file: 0 copy left in the old dir
        Ok(old.filter(|old| std::fs::remove_file(old).is_ok()))
    }

    /// Remove the file of step NAME in LAYER (a built-in: back to the built-in text).
    pub(crate) fn remove_step_file(&self, name: &str, layer: Layer) -> Result<(), String> {
        let dir = dir_of(layer, "steps", self.repo.as_deref()).ok_or("a built-in step has 0 file")?;
        let path = dir.join(format!("{name}.md"));

        std::fs::remove_file(&path).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub(crate) fn remove_sequence_file(&self, slug: &str, layer: Layer) -> Result<(), String> {
        let file = format!("{slug}.toml");
        let old = dir_of(layer, OLD_SEQUENCES, self.repo.as_deref()).map(|dir| dir.join(&file));
        let dir = dir_of(layer, SEQUENCES, self.repo.as_deref()).ok_or("a built-in sequence has 0 file")?;
        let path = dir.join(&file);
        let old_gone = old.is_some_and(|old| std::fs::remove_file(old).is_ok());

        match std::fs::remove_file(&path) {
            Err(_) if old_gone => Ok(()),
            done => done.map_err(|error| format!("{}: {error}", path.display())),
        }
    }

    /// A free name: BASE, else BASE-2, BASE-3, ...
    pub(crate) fn free_step_name(&self, base: &str) -> String {
        free(base, |name| self.step(name).is_some())
    }

    /// A file that does not parse is no sequence of the library, its name is taken all the same.
    pub(crate) fn free_sequence_slug(&self, base: &str) -> String {
        let dirs: Vec<PathBuf> = [Layer::User, Layer::Repo]
            .into_iter()
            .flat_map(|layer| [SEQUENCES, OLD_SEQUENCES].map(|kind| dir_of(layer, kind, self.repo.as_deref())))
            .flatten()
            .collect();

        free(base, |name| {
            self.sequences.iter().any(|sequence| sequence.slug == name)
                || dirs.iter().any(|dir| dir.join(format!("{name}.toml")).exists())
        })
    }

    /// Renames step OLD to NEW in each sequence that uses it; a built-in sequence gets a user copy.
    pub(crate) fn rename_step(&self, old: &str, new: &str) -> Result<(), String> {
        if !valid_name(new) {
            return Err(format!("step name {new:?}: letters, digits, - and _ only"));
        }

        if self.step(new).is_some() {
            return Err(format!("step {new} exists already"));
        }

        let mut step = self.step(old).cloned().ok_or_else(|| format!("no step {old}"))?;

        if Self::is_builtin_step(old) {
            return Err("a built-in step keeps its name: duplicate it".into());
        }

        step.name = new.to_string();
        self.save_step(&step)?;
        self.remove_step_file(old, step.layer)?;

        for sequence in self.users_of(old) {
            let mut renamed = sequence.clone();

            rename_step_uses(old, new, &mut renamed);

            self.save_sequence(&renamed)?;
        }

        Ok(())
    }

    /// Delete step NAME: each sequence that uses it gets the text as a one-off node.
    pub(crate) fn delete_step(&self, name: &str) -> Result<usize, String> {
        let step = self.step(name).cloned().ok_or_else(|| format!("no step {name}"))?;
        if step.layer == Layer::Builtin {
            return Err("a built-in step stays: edit it, or remove it from the sequences".into());
        }

        let users: Vec<Sequence> = self.users_of(name).into_iter().cloned().collect();

        for mut sequence in users.iter().cloned() {
            inline_removed_step(name, &step, &mut sequence);

            self.save_sequence(&sequence)?;
        }

        self.remove_step_file(name, step.layer)?;

        Ok(users.len())
    }
}

fn inline_removed_step(name: &str, step: &Step, sequence: &mut Sequence) {
    for node in &mut sequence.steps {
        if node.uses.as_deref() == Some(name) {
            *node = inline(node, step);
        }
    }
}

/// Err: FILE is there and does not read as a sequence. A save would replace the owner's text: 0.
fn check_readable(slug: &str, file: &Path) -> Result<(), String> {
    let read = match std::fs::read_to_string(file) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        read => read.map_err(|error| error.to_string()),
    };

    read.and_then(|text| parse_sequence(slug, &text))
        .map(|_| ())
        .map_err(|error| format!("{}: {error}", file.display()))
}

/// Each node keeps the id it had: loops, outcomes and `needs` name it.
fn rename_step_uses(old: &str, new: &str, sequence: &mut Sequence) {
    let ids = node_ids(sequence);

    for (node, id) in sequence.steps.iter_mut().zip(ids) {
        if node.uses.as_deref() == Some(old) {
            node.id = Some(id);
            node.uses = Some(new.to_string());
        }
    }
}

pub(super) fn free(base: &str, taken: impl Fn(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }

    let mut number = 2;

    loop {
        let candidate = format!("{base}-{number}");
        if !taken(&candidate) {
            return candidate;
        }

        number += 1;
    }
}
