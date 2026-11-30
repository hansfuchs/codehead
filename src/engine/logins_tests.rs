use super::*;

#[test]
fn keychain_harnesses_have_a_login_variable() {
    let claude = built_in("claude");
    let cursor = built_in("cursor");
    let codex = built_in("codex");

    assert_eq!(claude, Some("CLAUDE_CODE_OAUTH_TOKEN"));
    assert_eq!(cursor, Some("CURSOR_API_KEY"));
    assert_eq!(codex, None);
}

#[test]
fn hint_only_on_macos_without_a_login() {
    let missing = hint("claude", true, false);
    let found = hint("claude", true, true);
    let linux = hint("claude", false, false);
    let file_login = hint("codex", true, false);

    assert!(missing.is_some_and(|text| text.contains("codehead login-token claude")));
    assert_eq!(found, None);
    assert_eq!(linux, None);
    assert_eq!(file_login, None);
}

#[test]
fn apply_sets_nothing_without_a_stored_token() {
    let mut command = Command::new("true");

    apply(&mut command, "claude");

    let names: Vec<_> = command.get_envs().map(|(name, _)| name.to_owned()).collect();

    assert!(!names.iter().any(|name| name == "CLAUDE_CODE_OAUTH_TOKEN"));
}
