use super::store::{Stored, secrets};
use super::*;

#[test]
fn hidden_logins_have_a_source() {
    let claude = get("claude").map(|login| login.variable);
    let hermes = get("hermes").map(|login| matches!(login.source, Source::Borrow("claude")));
    let goose = get("goose").map(|login| login.hidden_on.contains(&"linux"));
    let codex = get("codex").is_none();

    assert_eq!(claude, Some("CLAUDE_CODE_OAUTH_TOKEN"));
    assert_eq!(hermes, Some(true));
    assert_eq!(goose, Some(true));
    assert!(codex);
}

#[test]
fn hint_only_where_the_sandbox_hides_the_login() {
    let claude = get("claude").unwrap();
    let hermes = get("hermes").unwrap();

    let missing = hint(claude, "macos", false);
    let found = hint(claude, "macos", true);
    let linux = hint(claude, "linux", false);
    let borrowed = hint(hermes, "macos", false);

    assert!(missing.is_some_and(|text| text.contains("codehead login-token claude")));
    assert_eq!(found, None);
    assert_eq!(linux, None);
    assert!(borrowed.is_some_and(|text| text.contains("codehead login-token claude")));
}

#[test]
fn apply_sets_no_token_in_tests() {
    let mut command = Command::new("true");

    apply(&mut command, "claude");

    let names: Vec<_> = command.get_envs().map(|(name, _)| name.to_owned()).collect();

    assert!(!names.iter().any(|name| name == "CLAUDE_CODE_OAUTH_TOKEN"));
}

#[test]
fn file_store_sets_its_variable_on_macos() {
    let mut command = Command::new("true");

    apply(&mut command, "cursor");

    let store: Vec<_> = command
        .get_envs()
        .filter(|(name, _)| *name == "AGENT_CLI_CREDENTIAL_STORE")
        .map(|(_, value)| value.map(std::ffi::OsStr::to_owned))
        .collect();

    if cfg!(target_os = "macos") {
        assert_eq!(store, [Some("file".into())]);
    } else {
        assert_eq!(store, Vec::<Option<std::ffi::OsString>>::new());
    }
}

#[test]
fn stored_tokens_parse_json_and_plain_text() {
    let json = Stored::parse(r#"{"token":"abc","minted":100}"#);
    let plain = Stored::parse(" abc \n");
    let empty = Stored::parse("  ");

    assert_eq!(
        json,
        Some(Stored {
            token: "abc".into(),
            minted: 100
        })
    );
    assert_eq!(
        plain,
        Some(Stored {
            token: "abc".into(),
            minted: 0
        })
    );
    assert_eq!(empty, None);
}

#[test]
fn fresh_tokens_are_younger_than_330_days() {
    let day = 24 * 3600;
    let token = Stored {
        token: "abc".into(),
        minted: 1000 * day,
    };
    let pasted = Stored {
        token: "abc".into(),
        minted: 0,
    };

    let young = token.fresh(1300 * day);
    let old = token.fresh(1331 * day);
    let unknown = pasted.fresh(1000 * day);

    assert!(young);
    assert!(!old);
    assert!(!unknown);
}

#[test]
fn keyring_secrets_become_upper_case_variables() {
    let mut found = secrets(r#"{"anthropic_api_key":"key","OPENAI_API_KEY":"other","depth":3}"#);
    let broken = secrets("not json");

    found.sort();

    assert_eq!(
        found,
        [
            ("ANTHROPIC_API_KEY".to_string(), "key".to_string()),
            ("OPENAI_API_KEY".to_string(), "other".to_string())
        ]
    );
    assert_eq!(broken, Vec::<(String, String)>::new());
}
