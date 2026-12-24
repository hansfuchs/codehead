use super::*;

/// The scripts Claude Code's settings run (status line, hooks): read only like the settings.
#[test]
fn scripts_the_claude_settings_run_are_read_only() {
    let home = crate::infra::fixture::temp_dir("claude-scripts");
    let settings = home.join("settings.json");

    std::fs::write(home.join("status.sh"), "").unwrap();
    std::fs::write(home.join("hook.sh"), "").unwrap();
    std::fs::write(home.join("braces.sh"), "").unwrap();
    std::fs::write(home.join("quoted.sh"), "").unwrap();
    std::fs::write(
        &settings,
        r#"{"statusLine":{"command":"~/status.sh"},"hooks":{"Stop":[{"hooks":[{"command":"bash \"$HOME/hook.sh\" --x"},{"command":"bash ${HOME}/braces.sh"},{"command":"\"$HOME\"/quoted.sh"}]}]}}"#,
    )
    .unwrap();

    let scripts = claude_scripts(&settings, &home);

    assert_eq!(
        scripts,
        ["hook.sh", "braces.sh", "quoted.sh", "status.sh"].map(|name| home.join(name))
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// The owner's sockets and key files in $HOME: hidden; the same in a checkout: kept.
#[test]
fn home_keys_and_sockets_are_hidden_but_the_checkouts_own() {
    let home = crate::infra::fixture::temp_dir("home-secrets");
    let checkout = home.join("projects/app");

    std::fs::create_dir_all(home.join(".tool")).unwrap();
    std::fs::create_dir_all(&checkout).unwrap();
    std::fs::write(home.join("HF.pfx"), "").unwrap();
    std::fs::write(home.join(".tool/session"), "").unwrap();
    std::fs::write(home.join(".tool/notes.txt"), "").unwrap();
    std::fs::write(checkout.join("test.pem"), "").unwrap();

    // a long $TMPDIR is over the length limit of a socket path (`SUN_LEN`, 104 bytes on macOS)
    let Ok(_server) = std::os::unix::net::UnixListener::bind(home.join(".tool/ipc.sock")) else {
        crate::infra::sandbox::skip_unsandboxed("a socket under this $TMPDIR is over SUN_LEN");
        return;
    };

    let mut hidden = home_secrets(&home, std::slice::from_ref(&checkout));

    hidden.sort();

    assert_eq!(
        hidden,
        [
            home.join(".tool/ipc.sock"),
            home.join(".tool/session"),
            home.join("HF.pfx")
        ]
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// Source code with login words is kept: 10 worktrees of `oauth.ts` once put the Seatbelt profile past `ARG_MAX`.
#[test]
fn login_named_source_code_stays_visible() {
    let home = crate::infra::fixture::temp_dir("home-logins");
    let src = home.join("repo/src");

    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(home.join("keys")).unwrap();

    for name in [
        "oauth.ts",
        "token.go",
        "credentials.ts",
        "id_test.go",
        "secret-config.md",
    ] {
        std::fs::write(src.join(name), "").unwrap();
    }

    for name in ["client_secret_1.json", "credentials", "github-token", "keys/id_ed25519"] {
        std::fs::write(home.join(name), "").unwrap();
    }

    let mut hidden = home_secrets(&home, &[]);

    hidden.sort();

    assert_eq!(
        hidden,
        [
            home.join("client_secret_1.json"),
            home.join("credentials"),
            home.join("github-token"),
            home.join("keys/id_ed25519")
        ]
    );

    let _ = std::fs::remove_dir_all(&home);
}
