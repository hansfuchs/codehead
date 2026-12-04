use super::*;

#[test]
fn codex_keeps_its_own_sandbox_outside_plan_mode() {
    let agent = |mode: &str, sandbox: Option<&str>| crate::engine::roster::Agent {
        mode: mode.into(),
        sandbox: sandbox.map(String::from),
        ..Default::default()
    };

    assert_eq!(codex_sandbox(&agent("plan", None), None, true), "read-only");
    assert_eq!(
        codex_sandbox(&agent("autopilot", Some("off")), None, false),
        "danger-full-access"
    );

    if cfg!(target_os = "linux") {
        assert_eq!(codex_sandbox(&agent("autopilot", None), None, true), "workspace-write");
        assert_eq!(
            codex_sandbox(&agent("supervised", None), None, false),
            "workspace-write"
        );
    }
}

#[test]
fn codex_runs_without_its_sandbox_for_an_agent_the_owner_let_out_of_the_thread_sandbox() {
    let ada = crate::engine::roster::Agent {
        name: "ada".into(),
        mode: "autopilot".into(),
        ..Default::default()
    };
    let mut thread = crate::engine::store::Thread::new("t", "task", std::path::Path::new("/tmp"), vec!["ada".into()]);

    thread.set_outside_sandbox("ada", true);

    let outside = codex_sandbox(&ada, Some(&thread), false);

    assert_eq!(outside, "danger-full-access");

    if cfg!(target_os = "linux") {
        thread.set_outside_sandbox("ada", false);

        assert_eq!(codex_sandbox(&ada, Some(&thread), false), "workspace-write");
    }
}

#[test]
fn claude_settings_turn_its_sandbox_on_and_fail_without_it() {
    let policy = Policy {
        write: vec![std::env::temp_dir()],
        ..Policy::default()
    };

    let settings = claude_settings(&policy, 4100);

    assert_eq!(settings["sandbox"]["enabled"], true);
    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert_eq!(settings["sandbox"]["network"]["httpProxyPort"], 4100);
    assert_eq!(
        settings["sandbox"]["filesystem"]["allowWrite"][0],
        std::env::temp_dir().display().to_string()
    );
}

/// bwrap + socat on the machine: Claude Code gets its own sandbox inside codehead's.
#[test]
fn claude_code_sandbox_turns_on_where_it_can_start() {
    let bwrap = matches!(crate::infra::sandbox::backend(), Ok(Backend::Bwrap(_)));

    if !bwrap || crate::infra::paths::which("socat").is_none() {
        crate::infra::sandbox::skip_unsandboxed("0 bwrap + socat on this machine");
        return;
    }

    let settings = claude_sandbox(&Policy::default()).expect("Claude Code's sandbox on");

    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert!(
        settings["sandbox"]["network"]["httpProxyPort"]
            .as_u64()
            .is_some_and(|port| port > 0)
    );
}

/// With a tools proxy, Claude Code's Bash finds the harness's own proxy socket hidden: it would
/// reach the vendors' APIs through it.
#[test]
fn a_tools_proxy_hides_the_harness_proxy_from_bash() {
    let socket = crate::infra::fixture::temp_dir("harness-proxy").join("t.proxy");

    std::fs::write(&socket, "").unwrap();
    let policy = Policy {
        network: Network::Proxy(Endpoint::Unix(socket.clone())),
        tools: Some("/run/t-tools.proxy".into()),
        ..Policy::default()
    };

    let hidden = claude_settings(&policy, 3129)["sandbox"]["filesystem"]["denyRead"].clone();
    let open = claude_settings(&Policy { tools: None, ..policy }, 3128)["sandbox"]["filesystem"]["denyRead"].clone();

    assert_eq!(hidden, serde_json::json!([socket.display().to_string()]));
    assert_eq!(open, serde_json::json!([]));
}
