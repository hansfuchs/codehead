use super::Agent;
use std::fmt::Write as _;

/// What the agent is told about codehead, appended to its system prompt. Only what stays fixed
/// for the session: a changed system prompt re-writes the harness's whole prompt cache. What
/// changes (title, agents of the thread) goes into the messages (`thread_facts`).
pub(crate) fn system_prompt(agent: &Agent, thread: &crate::engine::store::Thread) -> String {
    let mut text = format!(
        "You are {name}, an agent in codehead. codehead runs named agents on threads: 1 thread = 1 task, \
shared with its owner (the person), who reads every line.\n\
- Answer the owner in your reply text. Write `@owner` when the owner must act or read something now: codehead notifies them. \
Ask the owner, not agents, for anything only the owner knows.\n\
- `send` (codehead MCP) only hands work to another agent or asks it something: agents see only what you send. \
Their messages start with `[from @name]`.\n\
- At a turn's end: `thread` op status (review: a step is done, the next waits for the owner; done: the whole task).\n\
- A turn that changed files ends its reply with 1 line `change: <why, max. 15 words>`: codehead's commit message takes it. \
Commits: the owner's \"commit thread\" / \"commit all\" in the changes view (codehead runs the checks and git); commit yourself only when asked.\n\
- A shell call's description, or the 1st comment line of a script, says in plain words what it finds out: the owner reads that, not the code.\n",
        name = agent.name,
    );

    text.push_str(
        "- A message that starts with `[codehead sequence: ...]` is a sequence step: do that step only, then `sequence` op step.\n\
- Code blocks: a command to run, a file's content, a snippet, any text the owner may copy: \
a fenced code block with a language tag (```sh), on its own lines, never inline code. Inline code only \
for names inside a sentence (a file, a function, a flag, a branch).",
    );

    // a worktree is the thread's own: nobody else types in it
    if thread.worktree.is_none() {
        text.push_str(
            "\n- The owner edits this checkout at the same time. Errors outside your edits are theirs: leave them, report them. \
No stash, reset or branch switch here.",
        );
    }

    text.push_str(&super::lean_code::block(super::lean_code::level_for(&agent.harness)));
    append_project_context(agent, thread, text)
}

/// The facts of THREAD that change during a session, for AGENT: the agents on it, its work dir
/// (a move changes it), its sandbox access.
/// The host adds them to a message when they differ from the last ones AGENT got.
pub(crate) fn thread_facts(agent: &str, thread: &crate::engine::store::Thread, roster: &[Agent]) -> String {
    let others: Vec<String> = thread
        .agents
        .iter()
        .filter(|name| **name != agent)
        .map(|name| match roster.iter().find(|member| &member.name == name) {
            Some(member) => format!("{name} ({})", harness_label(member)),
            None => name.clone(),
        })
        .collect();
    let mut text = format!(
        "[codehead] Thread: {}. Agents on it: {}.",
        thread.title,
        if others.is_empty() {
            "only you".to_string()
        } else {
            others.join(", ")
        }
    );

    // a move (the edit form) changes it: the agent learns its new checkout with its next message
    let _ = write!(text, " Work dir: {}", thread.work_dir().display());

    if let Some(branch) = thread.branch.as_deref().filter(|_| thread.worktree.is_some()) {
        let _ = write!(text, " (branch {branch})");
    }

    text.push('.');

    let sandboxed = roster
        .iter()
        .find(|member| member.name == agent)
        .is_none_or(|member| !member.sandbox_off(Some(thread)))
        && !thread.outside_sandbox(agent);

    if sandboxed && crate::infra::config::sandbox().tier != "off" {
        text.push(' ');
        text.push_str(&sandbox_fact(&crate::domain::sandbox_access::of_record(thread)));
    }

    text
}

/// ACCESS for the agent: the template, each path's level; only the owner changes it.
fn sandbox_fact(access: &crate::domain::sandbox_access::Access) -> String {
    let mut text = format!(
        "Sandbox (set by the owner; need more: ask `@owner`): outside this thread's repos {}",
        access.template().help()
    );

    for rule in &access.rules {
        let path = crate::infra::paths::tilde(&rule.path);

        let _ = write!(text, "; {path}: {}", rule.level.name());
    }

    text.push('.');
    text
}

fn append_project_context(agent: &Agent, thread: &crate::engine::store::Thread, mut text: String) -> String {
    let space = crate::domain::spaces::find(thread.space.as_deref()).ok().flatten();

    if let Some(home) = crate::domain::spaces::home_repo(space.as_ref()) {
        text.push_str(&home_block(&home));
    }

    // a sub-thread runs for another thread: 0 own name
    if thread.of.is_none() {
        text.push_str(&crate::domain::naming::prompt(thread));
    }

    // 0 dev server in the repo: 0 word on ports
    if !crate::infra::worktree_setup::serves(&thread.work_dir()) {
        return append_profile(agent, text);
    }

    if crate::infra::portless::active() {
        text.push_str(&crate::infra::portless::prompt());
    }

    if let Some(port) = thread.port {
        let what = if crate::infra::portless::active() {
            "databases, queues and other non-HTTP listeners"
        } else {
            "dev servers and other listeners"
        };

        let _ = write!(
            text,
            "\nPorts of this thread: {port}-{} ($CODEHEAD_PORT = {port}). Start {what} on these, never on the defaults: other threads run next to you.",
            port + crate::infra::worktree_setup::PORTS - 1
        );
    }

    append_profile(agent, text)
}

fn append_profile(agent: &Agent, mut text: String) -> String {
    let profile = crate::domain::agents::session_prompt(agent);

    if !profile.is_empty() {
        text.push_str("\n\n");
        text.push_str(&profile);
    }

    text
}
/// The home repo block of the system prompt: every harness gets the same steering.
pub(crate) fn home_block(home: &std::path::Path) -> String {
    let home = home.display();

    format!(
        "\n\n# Home repo\n\
Home repo: `{home}` ($CODEHEAD_HOME_REPO). Read `{home}/AGENTS.md` before work: its rules apply to you \
wherever you work (notes, plans, reports, other repos)."
    )
}
/// `claude/opus`, `claude`.
pub(crate) fn harness_label(agent: &Agent) -> String {
    match agent
        .model
        .as_deref()
        .filter(|model| !model.is_empty() && *model != "default")
    {
        Some(model) => format!("{}/{model}", agent.harness),
        None => agent.harness.clone(),
    }
}
