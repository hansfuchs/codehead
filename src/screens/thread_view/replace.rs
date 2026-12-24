//! ⇄ replace: NEW takes over from OLD through a handoff document.
use super::pending::{Pending, takeover};
use super::{HANDOFF_CHARS, Msg, Path, View, client, json, store};
use std::fmt::Write;

impl View {
    /// NEW takes over from OLD with TEXT (`@new …`). OLD mid-turn: after its turn (esc interrupts it).
    pub(super) fn replace_or_queue(&mut self, new: String, old: String, text: String) {
        if !self.thread.busy.contains(&old) {
            self.run_replace(new, old, &text);
            return;
        }

        self.toast(format!(
            "{new} replaces {old} after {old}'s turn · esc: interrupt {old}"
        ));

        let dropped = self.prompt.queued.replace((new, old, text));

        if let Some((new, old, text)) = dropped
            && !only_name(&new, &text)
        {
            self.text_back(&text, Some((new, old)));
            self.toast("only 1 replace waits · the message of the 1st is back in the prompt");
        }
    }

    /// The waiting replace is off: its message back in the prompt. What to say; None: 0 replace waited.
    pub(super) fn drop_queued(&mut self) -> Option<String> {
        let (new, old, text) = self.prompt.queued.take()?;
        let dropped = format!("replace {old} → {new}: dropped");

        if only_name(&new, &text) {
            return Some(dropped);
        }

        self.text_back(&text, Some((new, old)));

        Some(format!("{dropped}, its message is back in the prompt"))
    }

    /// The message of a waiting replace (0 log has it yet).
    pub(super) fn queued_text(&self) -> Option<&str> {
        let (new, _, text) = self.prompt.queued.as_ref()?;

        (!only_name(new, text)).then_some(text.as_str())
    }

    /// NEW takes over from OLD: OLD leaves, NEW gets TEXT with the handoff.
    pub(super) fn run_replace(&mut self, new: String, old: String, text: &str) {
        let thread = store::load(&self.id);
        let remote = thread.as_ref().is_some_and(|thread| thread.remote.is_some());

        if !only_name(&new, text) {
            self.prompt.pending.push(Pending {
                replace: Some((new.clone(), old.clone())),
                ..Pending::new(text)
            });
            self.stream.dirty = true;
        }

        // git status, the handoff file, the host calls: off the UI thread
        let replacement = Replacement {
            convo: self.thread.last_of(&old, HANDOFF_CHARS),
            task: thread.map_or_default(|thread| thread.task),
            message: takeover(text, &new, &old),
            remote,
            new,
            old,
            id: self.id.clone(),
            tx: self.tx.clone(),
            cwd: self.cwd.clone(),
        };

        // NEW joins at the front of the box: in a narrow one, its card replaces OLD's
        self.bring_front(std::slice::from_ref(&replacement.new));
        std::thread::spawn(move || replacement.run());

        self.toast("replacing…");
    }
}

/// TEXT is `@new` alone: a replace from a menu, 0 words of the owner.
fn only_name(new: &str, text: &str) -> bool {
    text.trim().strip_prefix('@') == Some(new)
}

struct Replacement {
    new: String,
    old: String,
    convo: String,
    task: String,
    message: String,
    /// The agents run on another box: they cannot read a file of this one.
    remote: bool,
    id: String,
    tx: crate::infra::bus::Tx<Msg>,
    cwd: std::path::PathBuf,
}

impl Replacement {
    fn run(self) {
        let document = self.document();

        let replaced = self.prompt(&document).and_then(|prompt| {
            client::call(&self.id, &json!({"op": "leave", "agent": self.old, "to": self.new}))
                .and_then(|_| client::call(&self.id, &json!({"op": "prompt", "to": [self.new], "text": prompt})))
        });

        let _ = self.tx.send(Msg::Done("replace", replaced));
    }

    /// NEW's message: the owner's words, then where the handoff DOCUMENT is (remote: the document).
    fn prompt(&self, document: &str) -> Result<String, String> {
        let message = &self.message;

        if self.remote {
            return Ok(format!(
                "{message} The handoff: the task, the recent messages, the changed files.)\n\n{document}"
            ));
        }

        let file = write_handoff(&store::thread_dir(&self.id), &self.new, document)?;

        Ok(format!(
            "{message} Read {} first: the task, the recent messages, the changed files.)",
            file.display()
        ))
    }

    fn document(&self) -> String {
        let Self {
            new, old, convo, task, ..
        } = self;
        let changed = crate::domain::threads::git(&self.cwd, &["status", "--short"]).1;

        format!(
            "# Handoff: {old} → {new}\n\n{old} worked on this thread before you. It left the thread; you take over.\n\n## Task of the thread\n\n{task}\n\n## Recent messages of {old}\n\n{convo}\n\n## Changed files (git status --short in {})\n\n```\n{}```\n",
            self.cwd.display(),
            status_lines(&changed)
        )
    }
}

/// In the thread's own dir: the sandbox shows it to the agents of this thread only.
fn write_handoff(dir: &Path, new: &str, document: &str) -> Result<std::path::PathBuf, String> {
    let file = dir.join(format!("handoff-{}-{new}.md", crate::engine::now_ms() / 1000));

    std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&file, document))
        .map_err(|error| format!("handoff file: {error}"))?;

    Ok(file)
}

fn status_lines(text: &str) -> String {
    if text.trim().is_empty() {
        return "0 changes\n".to_string();
    }

    let mut changed = String::new();

    for line in text.lines().take(80) {
        let _ = writeln!(changed, "{line}");
    }

    changed
}

#[cfg(test)]
#[path = "thread_view_replace_tests.rs"]
mod tests;
