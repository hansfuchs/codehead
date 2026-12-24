use super::*;
use serde_json::json;

#[test]
fn guard_and_modes() {
    assert!(risky(&json!({"command": "rm -rf ~/x"})));
    assert!(risky(&json!({"command": ["git", "reset", "--hard"]})));
    assert!(risky(&json!({"command": "sudo make install"})));
    assert!(!risky(&json!({"command": "rm -rf target"})));
    assert!(!risky(&json!({"command": "cargo test"})));
    assert!(auto_allow("autopilot", "Bash", "execute", &json!({"command": "ls"})));
    assert!(!auto_allow(
        "autopilot",
        "Bash",
        "execute",
        &json!({"command": "sudo ls"})
    ));
    assert!(auto_allow("edits", "Edit", "edit", &json!({})));
    assert!(!auto_allow("edits", "Bash", "execute", &json!({"command": "ls"})));
    assert!(!auto_allow("supervised", "Edit", "edit", &json!({})));
    assert!(auto_allow("supervised", "codehead_send", "other", &json!({})));
}

/// A title that mentions codehead, a server named like it or a familiar kind is still an ask.
#[test]
fn only_codeheads_own_tools_run_without_an_ask() {
    assert!(own_tool("mcp__codehead__send", "other"));
    assert!(own_tool("codehead_thread", ""));
    assert!(!own_tool("echo codehead; rm -rf ~", "other"));
    assert!(!own_tool("codeheadx_send", "other"));
    assert!(!own_tool("codehead_send", "execute"));
    assert!(!own_tool("codehead_nope", "other"));
}

/// git's options before the subcommand, a `+ref` and quotes hide 0 risky command.
#[test]
fn risky_commands_are_found_behind_options_and_quotes() {
    let risky_cases = [
        "git -C repo push --force",
        "git -C 'my repo' -c user.name=x reset --hard",
        "git --git-dir=x/.git clean -fd",
        "git --no-pager branch -D old",
        "git push origin +main",
        "git push origin \"+main:main\"",
        "git push -uf origin main",
        "rm -rf \"/x\"",
        "rm -rf -- '/x'",
        "rm -rf \"${HOME}/x\"",
    ];
    let plain_cases = [
        "git -C repo push origin main",
        "git -C repo status",
        "git log --format=+%s",
        "rm -rf \"target\"",
    ];

    for cmd in risky_cases {
        assert!(risky(&json!({"command": cmd})), "{cmd}");
    }

    for cmd in plain_cases {
        assert!(!risky(&json!({"command": cmd})), "{cmd}");
    }
}
