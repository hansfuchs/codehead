use super::*;

/// Claude Code and Codex fork their sessions; an ACP agent forks where it can, else gets the log.
#[test]
fn the_branch_toast_names_acp_agents_and_their_fork_path() {
    let agents = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
        pairs
            .iter()
            .map(|(name, harness)| (name.to_string(), harness.to_string()))
            .collect()
    };

    assert_eq!(
        branch_toast(&agents(&[("ada", "claude"), ("bob", "codex")])),
        "branch: copying the thread…"
    );
    assert_eq!(
        branch_toast(&agents(&[("ada", "claude"), ("pi", "opencode")])),
        "branch: copying the thread… · pi: session/fork, else a new session with the thread's log"
    );
}
