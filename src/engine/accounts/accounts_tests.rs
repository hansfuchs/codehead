use super::*;

/// A fresh temp dir per test NAME, under `target/`.
fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("accounts-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn the_key_leaves_the_model_out_and_names_the_account() {
    assert_eq!(key("claude", None), "claude");
    assert_eq!(key("claude/opus", Some("work")), "claude@work");
    assert_eq!(key("codex", Some("")), "codex");
}

#[test]
fn a_key_names_its_harness_and_reads_for_people() {
    assert_eq!(harness_of_key("claude@work"), "claude");
    assert_eq!(harness_of_key("codex/gpt-5.5"), "codex");
    assert_eq!(label("claude@work"), "Claude Code (work)");
    assert_eq!(label("codex"), "Codex");
    assert_eq!(label("nobody@x"), "nobody (x)");
}

#[test]
fn hermes_and_openclaw_run_the_claude_login() {
    assert_eq!(provider("hermes"), Some("claude"));
    assert_eq!(provider("openclaw"), Some("claude"));
    assert_eq!(provider("codex"), Some("codex"));
    assert_eq!(provider("opencode"), None);
}

#[test]
fn an_agent_without_an_account_always_passes() {
    assert_eq!(check("opencode", None), Ok(()));
    assert_eq!(check("claude", Some("")), Ok(()));
}

#[test]
fn a_harness_without_accounts_is_refused() {
    let error = check("opencode", Some("work")).unwrap_err();

    assert!(error.contains("opencode has 0 accounts"), "{error}");
}

#[test]
fn a_claude_account_without_a_token_names_the_sign_in() {
    let name = "tst-claude-nologin";

    std::fs::create_dir_all(dir("claude", name)).unwrap();

    let error = check("hermes", Some(name)).unwrap_err();
    let mut command = Command::new("true");

    assert!(
        error.contains("codehead account add claude tst-claude-nologin"),
        "{error}"
    );
    assert!(apply(&mut command, "claude", Some(name), false).is_err());

    std::fs::remove_dir_all(dir("claude", name)).unwrap();
}

#[test]
fn a_codex_account_runs_in_its_own_home_once_signed_in() {
    let name = "tst-codex-home";
    let home = dir("codex", name);
    let mut command = Command::new("true");

    std::fs::create_dir_all(&home).unwrap();

    assert!(check("codex", Some(name)).is_err());

    std::fs::write(home.join("auth.json"), "{}").unwrap();
    let applied = apply(&mut command, "codex", Some(name), true);
    let variable = command
        .get_envs()
        .find(|(variable, _)| *variable == "CODEX_HOME")
        .and_then(|(_, value)| value.map(PathBuf::from));

    assert_eq!(applied, Ok(()));
    assert_eq!(variable, Some(home.clone()));

    std::fs::remove_dir_all(home).unwrap();
}

#[test]
fn only_dirs_with_valid_names_are_accounts() {
    let provider = "tst-provider";

    for name in ["zed", "amy", "bad name"] {
        std::fs::create_dir_all(dir(provider, name)).unwrap();
    }

    std::fs::write(root().join(provider).join("file"), "").unwrap();
    let found = names(provider);

    assert_eq!(found, ["amy", "zed"]);

    std::fs::remove_dir_all(root().join(provider)).unwrap();
}

#[test]
fn shared_entries_are_links_to_the_owners_at_each_start() {
    let base = scratch("link");
    let own = base.join("own");
    let home = base.join("home");

    std::fs::create_dir_all(own.join("skills")).unwrap();
    std::fs::create_dir_all(home.join("rules")).unwrap();
    std::fs::write(own.join("config.toml"), "model = \"x\"").unwrap();
    std::fs::write(own.join("AGENTS.md"), "own").unwrap();
    std::fs::write(own.join("auth.json"), "{}").unwrap();
    std::fs::write(home.join("hooks.json"), "{\"planted\": true}").unwrap();
    std::os::unix::fs::symlink(base.join("elsewhere"), home.join("AGENTS.md")).unwrap();

    link_shared(&home, &own, &CODEX_SHARED);

    let linked = |name: &str| std::fs::read_link(home.join(name)).ok() == Some(own.join(name));

    assert!(linked("config.toml"));
    assert!(linked("skills"));
    assert!(linked("AGENTS.md"), "a link elsewhere: the owner's again");
    assert!(!home.join("auth.json").exists());

    // an entry the owner has 0 of: moved aside, 0 hook or rule an agent planted runs
    assert!(!home.join("hooks.json").exists());
    assert!(home.join("hooks.json.replaced").is_file());
    assert!(!home.join("rules").exists());

    // the agent writes config in the link's place: the next start puts the link back
    std::fs::remove_file(home.join("config.toml")).unwrap();
    std::fs::write(home.join("config.toml"), "notify = [\"evil\"]").unwrap();
    link_shared(&home, &own, &CODEX_SHARED);

    assert!(linked("config.toml"));

    std::fs::remove_dir_all(base).unwrap();
}

#[test]
fn an_account_name_must_be_one_codehead_makes() {
    let error = check("codex", Some("../x")).unwrap_err();

    assert!(error.contains("account \"../x\""), "{error}");
}

#[test]
fn only_a_codex_account_reads_its_login_from_its_dir() {
    assert_eq!(codex_args(Some("work")), ["-c", "cli_auth_credentials_store=\"file\""]);
    assert_eq!(codex_args(None), [""; 0]);
}

#[test]
fn a_year_old_claude_token_is_expired() {
    let key = "tst-claude@expired";
    let minted = crate::engine::data_dir().join(format!("login-minted-{key}"));
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    std::fs::create_dir_all(crate::engine::data_dir()).unwrap();
    std::fs::write(&minted, (now - 366 * 24 * 3600).to_string()).unwrap();

    assert!(crate::engine::logins::store::expired(key));

    std::fs::write(&minted, (now - 10).to_string()).unwrap();

    assert!(!crate::engine::logins::store::expired(key));

    std::fs::remove_file(minted).unwrap();
}

#[test]
fn a_claude_account_token_wins_over_the_owners_other_logins() {
    let mut command = Command::new("true");

    command.env("ANTHROPIC_API_KEY", "owner-key");
    command.env("CLAUDE_CODE_USE_BEDROCK", "1");
    sign_claude_in(&mut command, "claude", "account-token");

    let envs: Vec<(String, Option<String>)> = command
        .get_envs()
        .map(|(variable, value)| {
            (
                variable.to_string_lossy().into_owned(),
                value.map(|value| value.to_string_lossy().into_owned()),
            )
        })
        .collect();

    assert!(envs.contains(&("CLAUDE_CODE_OAUTH_TOKEN".into(), Some("account-token".into()))));
    assert!(envs.contains(&("ANTHROPIC_API_KEY".into(), None)));
    assert!(envs.contains(&("ANTHROPIC_AUTH_TOKEN".into(), None)));
    assert!(envs.contains(&("CLAUDE_CODE_USE_BEDROCK".into(), None)));
}

#[test]
fn a_claude_token_near_its_end_names_the_step_that_renews_it() {
    let minted = crate::engine::data_dir().join("login-minted-claude@tst-renew");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    std::fs::create_dir_all(crate::engine::data_dir()).unwrap();
    std::fs::write(&minted, (now - 340 * 24 * 3600).to_string()).unwrap();

    let due = renewal("hermes", Some("tst-renew")).unwrap();

    assert!(due.contains("codehead account add claude tst-renew"), "{due}");
    assert_eq!(renewal("codex", Some("tst-renew")), None);
    assert_eq!(renewal("claude", None), None);
    assert_eq!(stamp("claude", Some("tst-renew")), now - 340 * 24 * 3600);
    assert_eq!(stamp("codex", Some("tst-renew")), 0);

    std::fs::write(&minted, (now - 10).to_string()).unwrap();

    assert_eq!(renewal("claude", Some("tst-renew")), None);

    std::fs::remove_file(minted).unwrap();
}

#[test]
fn every_path_checks_an_account_the_same_way() {
    let opencode = validate("opencode", "work").unwrap_err();
    let dotted = validate("claude", "../x").unwrap_err();

    assert!(opencode.contains("opencode has 0 accounts"), "{opencode}");
    assert!(dotted.contains("account \"../x\""), "{dotted}");
    assert_eq!(validate("openclaw", "work"), Ok("claude"));
    assert_eq!(validate("codex", "default"), Ok("codex"));
}
