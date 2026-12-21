//! Action steps: a fixed job the sequence's agent does; codehead writes its task from the repo,
//! behind the same guards as the changes view's PR buttons.

use super::sequence_waits::report_owner_wait;
use super::sequences::sequence_save;
use super::{Host, Value, store};
use crate::domain::changes::{Changes, base_branch, load_from, pr_task, read_marks, with_evidence};
use crate::engine::checks::{Gate, add_override, evaluate, pr_section};
use crate::engine::sequences::run::{SequenceState, Wait};
use crate::engine::sequences::{Kind, Resolved};

/// The current step of STATE in NODES is an action: its task goes in (a log line says what it
/// opens), or the sequence waits for the owner with why (the reply).
pub(super) fn prepare_action(
    agent: &str,
    thread: &store::Thread,
    state: &mut SequenceState,
    nodes: &mut [Resolved],
    host: &mut Host,
) -> Result<Option<Value>, String> {
    let Some(step) = nodes.get_mut(state.node).filter(|step| step.kind == Kind::Action) else {
        return Ok(None);
    };

    match action_task(thread, step, state.node_started) {
        Ok((task, line)) => {
            step.text = task;
            host.sequence_log(agent, "step", line);
            Ok(None)
        }
        Err(why) => {
            state.hold(Wait::Action, crate::engine::now_ms());
            state.why = Some(why);
            sequence_save(agent, state, host)?;

            let step = step.clone();

            Ok(Some(report_owner_wait(
                host,
                agent,
                &step,
                state,
                &String::new(),
                &Wait::Action,
            )))
        }
    }
}

/// STEP's PR task and its log line (`↑ open a draft PR · feat → main · 3 commits`), or why it
/// cannot go out: 0 own branch, 0 commit ahead, the ship gate blocks (0 owner's override since
/// SINCE, the step's start).
fn action_task(thread: &store::Thread, step: &Resolved, since: u64) -> Result<(String, String), String> {
    let dir = thread.work_dir();
    let changes = load_from(&dir, true)?;
    let branch = crate::domain::threads::current_branch(&dir);
    let draft = step.act == "draft-pr";

    if changes.base == "HEAD" || branch.is_empty() || branch == "HEAD" {
        let on = if branch.is_empty() || branch == "HEAD" {
            "a detached HEAD"
        } else {
            &branch
        };

        return Err(format!("this thread works on {on}: a PR needs its own branch"));
    }

    let base = base_branch(&changes.base).to_string();

    if changes.ahead == 0 {
        return Err(format!("0 commits ahead of {base}: commit the thread"));
    }

    let (gate, tree) = ship_gate(thread, &changes, draft);
    if gate.blocked() && !opened(thread, tree.as_deref(), since) {
        return Err(gate.summary());
    }

    let task = with_evidence(pr_task(&branch, &changes.base, draft), &pr_section(&thread.id));
    let commits = crate::domain::naming::counted(changes.ahead, "commit");

    Ok((task, format!("↑ {} · {branch} → {base} · {commits}", step.title)))
}

/// The changes view's ship gate for THREAD: red or stale checks, unread files (a draft PR is for
/// reading: 0 unread count). With the tree it was read at.
fn ship_gate(thread: &store::Thread, changes: &Changes, draft: bool) -> (Gate, Option<String>) {
    let tree = crate::engine::edits::tree(&thread.work_dir());
    let marks = read_marks(&thread.id);

    let unread = if draft {
        0
    } else {
        changes
            .files
            .iter()
            .filter(|file| marks.get(&file.path) != Some(&file.hash))
            .count()
    };

    let ledger = crate::engine::checks::load(&thread.id);

    (evaluate(ledger.as_ref(), tree.as_deref(), unread, Vec::new()), tree)
}

/// The owner chose `open anyway` at this step (since SINCE) for the tree as it is: the override
/// covers the gate, even one whose items changed since (the override starts the ledger: 0 run →
/// stale).
fn opened(thread: &store::Thread, tree: Option<&str>, since: u64) -> bool {
    crate::engine::checks::load(&thread.id)
        .and_then(|ledger| ledger.overrides.last().cloned())
        .is_some_and(|last| last.at >= since && Some(last.tree.as_str()) == tree)
}

/// The owner's `open` at the action STEP: the ship gate's items now go into the ledger's
/// overrides (the PR body lists them), as the changes view's "ship anyway".
pub(super) fn override_ship_gate(thread: &store::Thread, step: &Resolved) -> Result<(), String> {
    let changes = load_from(&thread.work_dir(), true)?;
    let (gate, tree) = ship_gate(thread, &changes, step.act == "draft-pr");
    if !gate.blocked() {
        return Ok(());
    }

    add_override(&thread.id, &gate.items, &tree.unwrap_or_default());
    Ok(())
}

/// The PR the action STEP opened: the last URL in RUNNER's last text (its task ends with it).
pub(super) fn opened_pr(step: &Resolved, runner: &str, host: &Host) -> Option<String> {
    if step.kind != Kind::Action {
        return None;
    }

    let last = store::events_tail(&host.id, 1 << 16)
        .into_iter()
        .rev()
        .filter(|event| event.agent.as_deref() == Some(runner))
        .find_map(|event| match event.kind {
            store::Kind::Text { text } => Some(text),
            _ => None,
        })?;

    last.split_whitespace()
        .rev()
        .find(|word| word.starts_with("https://"))
        .map(|word| word.trim_end_matches(['.', ')', '`']).to_string())
}

#[cfg(test)]
#[path = "sequence_actions_tests.rs"]
mod tests;
