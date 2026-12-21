//! Guest steps: a step with `agent = "DNA"` runs on that agent; the sequence stays its owner's,
//! and the owner goes on once the guest reports the step done (`sequence` op step, `of`: owner).

use crate::engine::roster;
use crate::engine::sequences::{OUTLINE_HEAD, Resolved};
use crate::engine::store::Thread;

/// Who runs STEP of OWNER's sequence: its guest, else OWNER (also when the guest is not an active
/// roster agent: the same rule as the rail's warning).
pub(super) fn runner<'a>(owner: &'a str, step: &'a Resolved) -> &'a str {
    if step.agent.is_empty() || roster::get(&step.agent).is_none_or(|guest| guest.archived) {
        owner
    } else {
        &step.agent
    }
}

/// The log line when STEP names a guest the roster lacks (0: none).
pub(super) fn missing_guest(owner: &str, step: &Resolved) -> Option<String> {
    (!step.agent.is_empty() && runner(owner, step) == owner && step.agent != owner).then(|| {
        format!(
            "@{}: 0 such agent in the roster · step {} runs on @{owner}",
            step.agent, step.title
        )
    })
}

/// MESSAGE for the agent that runs STEP: a guest learns whose sequence, task and step it serves.
pub(super) fn address(owner: &str, step: &Resolved, thread: &Thread, message: String) -> String {
    if runner(owner, step) == owner {
        return message;
    }

    // a guest gets its step, not the owner's whole plan
    let message = match message.split_once(OUTLINE_HEAD) {
        Some((head, rest)) => format!("{head}{}", rest.find("\n\n---").map_or("", |at| &rest[at..])),
        None => message,
    };

    let task = if thread.title.trim().is_empty() {
        &thread.task
    } else {
        &thread.title
    };

    let task: String = task.lines().next().unwrap_or_default().chars().take(80).collect();

    format!(
        "[you run step {id} of @{owner}'s sequence · task: {task} · @{owner}'s changes are in the work dir]\n\
         [report it with `sequence` op step, `of`: {owner}, `step`: {id}; then @{owner} goes on]\n\n{message}",
        id = step.id
    )
}
