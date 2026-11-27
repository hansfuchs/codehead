//! Tool groups of the codehead MCP server: a session gets the groups its thread uses, not all.
//! The set stays fixed for a session's life (a changed tool list re-writes the harness's whole
//! prompt cache): a group the next message needs restarts an idle session (resumed) with it.

use crate::engine::store::Thread;

/// Every session: `send`, `agents`, `thread`.
pub(crate) const CORE: &str = "core";
/// `projects`: the repo has projects the agents may assign.
pub(crate) const PROJECTS: &str = "projects";
/// `review`: comments on the changes.
pub(crate) const REVIEW: &str = "review";
/// `flow`: steps of the agent's flow.
pub(crate) const FLOW: &str = "flow";
/// `stash`: entries of the owner's stash to name or restore.
pub(crate) const STASH: &str = "stash";
/// `thread_read`: the thread continues another (a chain), or the message names a thread.
pub(crate) const LINEAGE: &str = "lineage";
/// `workers`: read-only explorers (`>split`).
pub(crate) const WORKERS: &str = "workers";
/// `thread_create`: the message asks for another thread.
pub(crate) const SPAWN: &str = "spawn";

/// Words of a message that asks for another thread.
const SPAWN_WORDS: [&str; 6] = [
    "new thread",
    "another thread",
    "separate thread",
    "own thread",
    "follow-up thread",
    "thread_create",
];

/// The groups AGENT on THREAD needs for MESSAGE (sorted, `core` first).
pub(crate) fn needed(thread: &Thread, agent: &str, message: &str) -> Vec<&'static str> {
    let lower = message.to_lowercase();
    let flow = thread.flow_of(agent).is_some() || message.contains("[codehead flow:");
    let review = flow
        || lower.contains("review")
        || lower.contains("comment")
        || !crate::domain::changes::read_comments(&thread.id).is_empty();
    let wanted = [
        (PROJECTS, crate::domain::projects::assignable(thread)),
        (REVIEW, review),
        (FLOW, flow),
        (STASH, message.contains("[codehead stash]")),
        (LINEAGE, thread.parent.is_some() || names_thread(message)),
        (WORKERS, message.contains("[codehead split]")),
        (SPAWN, SPAWN_WORDS.iter().any(|words| lower.contains(words))),
    ];

    std::iter::once(CORE)
        .chain(wanted.into_iter().filter(|(_, on)| *on).map(|(group, _)| group))
        .collect()
}

/// MESSAGE holds the id of a thread (16 hex chars): the owner asks to read it.
fn names_thread(message: &str) -> bool {
    message
        .split(|char: char| !char.is_ascii_alphanumeric())
        .filter(|word| word.len() == 16 && word.chars().all(|char| char.is_ascii_hexdigit()))
        .any(|word| crate::engine::store::thread_dir(word).join("thread.json").is_file())
}

/// `core,review`: $`CODEHEAD_TOOLS` of the MCP server.
pub(crate) fn join(groups: &[&str]) -> String {
    groups.join(",")
}

/// The groups of $`CODEHEAD_TOOLS` VALUE; None (unset): every group.
pub(crate) fn parse(value: Option<&str>) -> Option<Vec<String>> {
    value.map(|list| {
        list.split(',')
            .filter(|group| !group.is_empty())
            .map(String::from)
            .collect()
    })
}
