use super::{Act, KeyCode, KeyEvent, KeyModifiers, Op, Outcome, PRow, View, patch};

impl View {
    /// The review's cursor on file I's head (the filter clears when it hides the file).
    pub(in crate::features::changes) fn jump_file(&mut self, i: usize) {
        jump_file_view(self, i);
    }

    /// The review's cursor on comment CI (its box opens).
    pub(in crate::features::changes) fn jump_comment(&mut self, ci: usize) {
        let Some(path) = self.comment_path(ci) else { return };
        let Some(i) = self.changes.files.iter().position(|file| file.path == path) else {
            return;
        };

        if self.folded(&self.changes.files[i]) && !self.toggled.remove(&path) {
            self.toggled.insert(path);
        }

        self.layout.built = None;
        self.jump_file(i);

        if let Some(row) = self.layout.rows.iter().position(|row| row.comment == Some(ci)) {
            self.at = row;
            self.top = row.saturating_sub(3);
        }
    }

    /// s: the staged section's rows unstage, the others stage.
    pub(super) fn panel_stage(&mut self) -> Act {
        let paths = targets(self);
        if paths.is_empty() {
            return Act::Toast("0 files · space: pick files".into());
        }

        let unstage = matches!(self.scm.rows.get(self.scm.at), Some(PRow::File(_, true)));

        let (started, act) = self.try_op(if unstage {
            Op::UnstageFiles(paths)
        } else {
            Op::StageFiles(paths)
        });

        if started {
            self.scm.picked.clear();
        }

        act
    }

    /// p: whole files into the stash.
    pub(super) fn panel_stash(&mut self) -> Act {
        panel_stash_view(self)
    }

    /// Restore stash entry ID: its agent gets the patch.
    pub(in crate::features::changes) fn restore(&mut self, id: &str) -> Act {
        use crate::features::changes::stash;

        let kept = self.row_here();

        let asked = stash::update(&self.id, |all| {
            let entry = all.iter_mut().find(|entry| entry.id == id);

            Ok(entry.map(mark_restoring))
        });

        self.stash_state.stash = stash::read(&self.id);
        self.stash_state.stash_at = stash::stamp(&self.id);
        self.back_on_row(kept);

        let (msg, who) = match asked {
            Ok(Some(asked)) => asked,
            Ok(None) => return Act::None,
            Err(error) => return Act::Toast(error),
        };

        self.operation_state.outbox.push(msg);

        Act::Toast(format!("restore → {who}"))
    }

    /// m: the commit message takes the keys (the panel opens).
    pub(in crate::features::changes) fn focus_message(&mut self) {
        self.scm.shown = true;
        self.scm.focus = true;
        self.scm.msg_focus = true;
    }

    /// A key for the commit message.
    pub(super) fn msg_key(&mut self, key: KeyEvent) -> Act {
        msg_key_view(self, key)
    }
}

/// The panel's picked files, else the cursor's file.
fn targets(view: &View) -> Vec<String> {
    let known: Vec<String> = view
        .changes
        .files
        .iter()
        .map(|file| file.path.clone())
        .filter(|path| view.scm.picked.contains(path))
        .collect();
    if !known.is_empty() {
        return known;
    }

    match view.scm.rows.get(view.scm.at) {
        Some(PRow::File(i, _)) => view
            .changes
            .files
            .get(*i)
            .map_or_default(|file| vec![file.path.clone()]),
        _ => Vec::new(),
    }
}

fn commit(view: &mut View) -> Act {
    let msg = view.scm.msg.text().trim().to_string();
    if msg.is_empty() {
        return Act::Toast("0 message · ctrl+g: draft one".into());
    }

    if !view.has_staged() {
        return Act::Toast("0 staged files · s: stage".into());
    }

    let (started, act) = view.try_op(Op::Commit(msg.clone()));
    if !started {
        return act;
    }

    view.scm.msg.set_text("");
    view.scm.msg_focus = false;

    // the keys back to the review: P (push), O (PR) work at once
    view.scm.focus = false;
    view.scm.drafting = None;
    view.operation_state.message = Some(msg);

    act
}

fn draft(view: &mut View) -> Act {
    if view.scm.drafting.is_some() {
        return Act::None;
    }

    if !view.has_staged() {
        return Act::Toast("0 staged files: 0 draft".into());
    }

    let (tx, rx) = crate::infra::bus::channel();
    let (dir, id) = (view.dir.clone(), view.id.clone());

    std::thread::spawn(move || {
        let why = crate::domain::ship::intent(&id, crate::domain::ship::last_commit_ms(&dir));
        let _ = tx.send(crate::features::changes::draft_message(&id, &dir, &why));
    });

    view.scm.drafting = Some((view.scm.msg.text(), rx));

    Act::Toast("drafting the commit message…".into())
}

/// The keys from the commit message to list row AT (clamped).
fn leave_message(at: usize, view: &mut View) {
    view.scm.msg_focus = false;
    view.sync_rows();
    view.scm.at = at.min(view.scm.rows.len().saturating_sub(1));
}

fn jump_file_view(view: &mut View, i: usize) {
    // a commit in the review's place: the changes come back
    view.peek = None;

    if !view.layout.rows.iter().any(|row| row.head && row.file == i) && !view.filter_state.filter.is_empty() {
        view.filter_state.filter.clear();
        view.layout.built = None;
    }

    view.rebuild_here();

    if let Some(head) = view.layout.rows.iter().position(|row| row.head && row.file == i) {
        view.at = head;
        view.top = head.saturating_sub(1);
    }
}

/// ENTRY is on its way back: the ask for its agent, the agent.
fn mark_restoring(entry: &mut crate::features::changes::stash::Entry) -> (String, String) {
    entry.restoring = true;

    (
        crate::features::changes::stash::restore_ask(entry),
        entry.agent.clone().unwrap_or_else(|| "the lead".into()),
    )
}

fn panel_stash_view(view: &mut View) -> Act {
    let paths = targets(view);
    if paths.is_empty() {
        return Act::Toast("0 files · space: pick files".into());
    }

    let items = paths
        .into_iter()
        .map(|path| {
            (
                path,
                String::new(),
                patch::Pick {
                    all: true,
                    ..Default::default()
                },
            )
        })
        .collect();

    let (started, act) = view.stash_op(items);

    if started {
        view.scm.picked.clear();
    }

    act
}

fn msg_key_view(view: &mut View, key: KeyEvent) -> Act {
    let send = key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER);

    match key.code {
        KeyCode::Esc => view.scm.msg_focus = false,
        KeyCode::Enter if send => return commit(view),
        // ↓ on the last row: the list's 1st row; page down: its last row
        KeyCode::Down if !send && view.scm.msg.on_last_row() => leave_message(0, view),
        KeyCode::PageDown => leave_message(usize::MAX, view),
        KeyCode::Char('g') if key.modifiers.contains(KeyModifiers::CONTROL) => return draft(view),
        _ => {
            if !matches!(view.scm.msg.key(key), Outcome::Handled) && key.code == KeyCode::Enter {
                view.scm.msg.newline();
            }
        }
    }

    Act::None
}
