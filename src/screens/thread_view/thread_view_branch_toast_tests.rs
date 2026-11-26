use super::*;

/// Claude Code and Codex fork their sessions; an ACP agent's branch starts fresh: the toast names it.
#[test]
fn the_branch_toast_names_agents_that_start_fresh() {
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
        "branch: copying the thread… · pi start fresh (ACP: 0 session fork, 0 history)"
    );
}
