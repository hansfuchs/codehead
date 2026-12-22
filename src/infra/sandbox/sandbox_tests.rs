use super::*;

fn temp(name: &str) -> PathBuf {
    crate::infra::fixture::temp_dir(&format!("sandbox-{name}"))
        .canonicalize()
        .unwrap()
}

#[test]
fn rules_go_parents_first_so_a_child_rule_wins() {
    let root = temp("rules");
    let worktrees = root.join("worktrees");
    let own = worktrees.join("own");
    let config = own.join(".git-config");

    std::fs::create_dir_all(&own).unwrap();
    std::fs::write(&config, "").unwrap();

    let policy = Policy {
        write: vec![own.clone()],
        hide: vec![worktrees.clone(), root.join("missing")],
        protect: vec![config.clone()],
        ..Policy::default()
    };

    let rules = policy.rules();

    assert_eq!(
        rules,
        vec![(Rule::Hide, worktrees), (Rule::Write, own), (Rule::Protect, config)]
    );
}

/// Dirs between a write path and a read-only file in it are mount points: a `mv` of one would take the file away.
#[test]
fn the_dirs_above_a_read_only_file_are_pinned() {
    let root = temp("pinned");
    let settings = root.join(".claude/sub/settings.json");

    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "{}").unwrap();

    let policy = Policy {
        write: vec![root.clone()],
        protect: vec![settings.clone()],
        ..Policy::default()
    };

    assert_eq!(
        policy.rules(),
        vec![
            (Rule::Write, root.clone()),
            (Rule::Write, root.join(".claude")),
            (Rule::Write, root.join(".claude/sub")),
            (Rule::Protect, settings),
        ]
    );
}

#[test]
fn bwrap_hides_dirs_with_tmpfs_files_with_dev_null() {
    let root = temp("bwrap");
    let secrets = root.join(".ssh");
    let env = root.join(".env");

    std::fs::create_dir_all(&secrets).unwrap();
    std::fs::write(&env, "TOKEN=1").unwrap();

    let policy = Policy {
        write: vec![root.clone()],
        hide: vec![secrets.clone(), env.clone()],
        ..Policy::default()
    };

    let args: Vec<String> = bwrap::args(&policy)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let text = args.join(" ");

    assert!(text.starts_with("--ro-bind / / --dev /dev --unshare-pid --proc /proc"));
    assert!(text.contains(&format!("--bind {0} {0}", root.display())));
    assert!(text.contains(&format!("--tmpfs {}", secrets.display())));
    assert!(text.contains(&format!("--ro-bind /dev/null {}", env.display())));
    assert!(!text.contains("--unshare-net"));
}

#[test]
fn bwrap_with_a_proxy_socket_has_0_network() {
    let policy = Policy {
        network: Network::Proxy(Endpoint::Unix("/run/x.proxy".into())),
        ..Policy::default()
    };

    let args = bwrap::args(&policy);

    assert!(args.iter().any(|arg| arg == "--unshare-net"));
}

/// Seatbelt: a stat of the dirs above the own worktree passes (git needs it), their contents stay hidden.
#[test]
fn seatbelt_lets_git_stat_the_way_to_a_worktree_in_a_hidden_dir() {
    let root = temp("seatbelt-passage");
    let worktrees = root.join("worktrees");
    let own = worktrees.join("team").join("own");

    std::fs::create_dir_all(&own).unwrap();

    let policy = Policy {
        write: vec![own.clone()],
        hide: vec![worktrees.clone()],
        ..Policy::default()
    };

    let profile = seatbelt::profile(&policy);
    let stat = |dir: &Path| format!("(allow file-read-metadata (literal \"{}\"))", dir.display());

    assert!(profile.contains(&stat(&worktrees)), "{profile}");
    assert!(profile.contains(&stat(&worktrees.join("team"))), "{profile}");
    assert!(!profile.contains(&stat(&own)), "{profile}");
    assert!(!profile.contains(&stat(&root)), "{profile}");
}

/// Seatbelt: a dir between a write path and a protected file stays put, a `mv` would make the file writable.
#[test]
fn seatbelt_pins_the_dirs_between_a_write_path_and_a_protected_file() {
    let root = temp("seatbelt-pin");
    let peer = root.join(".git").join("worktrees").join("peer");
    let pointer = peer.join("gitdir");

    std::fs::create_dir_all(&peer).unwrap();
    std::fs::write(&pointer, "x").unwrap();

    let policy = Policy {
        write: vec![root.clone()],
        protect: vec![pointer.clone()],
        ..Policy::default()
    };

    let profile = seatbelt::profile(&policy);

    let pin = |dir: &Path| {
        format!(
            "(deny file-write* (literal \"{}\"))",
            dir.canonicalize().unwrap().display()
        )
    };

    assert!(profile.contains(&pin(&peer)), "{profile}");
    assert!(
        profile.contains(&pin(&root.join(".git").join("worktrees"))),
        "{profile}"
    );
    assert!(!profile.contains(&pin(&root)), "{profile}");
}

#[test]
fn seatbelt_denies_writes_then_allows_the_write_paths() {
    let root = temp("seatbelt");
    let secrets = root.join(".ssh");

    std::fs::create_dir_all(&secrets).unwrap();

    let policy = Policy {
        write: vec![root.clone()],
        hide: vec![secrets.clone()],
        network: Network::Proxy(Endpoint::Tcp(4000)),
        ..Policy::default()
    };

    let profile = seatbelt::profile(&policy);
    let write = profile.find(&format!(
        "(allow file-read* file-write* (subpath \"{}\"))",
        root.display()
    ));
    let hide = profile.find(&format!(
        "(deny file-read* file-write* (subpath \"{}\"))",
        secrets.display()
    ));

    assert!(profile.contains("(deny file-write*)"));
    assert!(write.is_some() && hide.is_some() && write < hide);
    assert!(profile.contains("(deny network-outbound)"));
}

#[test]
fn a_proxy_endpoint_sets_the_proxy_env_and_the_bridge() {
    let backend = Backend::Bwrap("/usr/bin/bwrap".into());
    let policy = Policy {
        network: Network::Proxy(Endpoint::Unix("/run/t.proxy".into())),
        ..Policy::default()
    };

    let command = command(&backend, &policy, "claude", Path::new("/"), Path::new("/bin/codehead"));
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    let env: Vec<(String, String)> = command
        .get_envs()
        .filter_map(|(key, value)| {
            Some((
                key.to_string_lossy().into_owned(),
                value?.to_string_lossy().into_owned(),
            ))
        })
        .collect();

    assert!(args.ends_with(&[
        "--".into(),
        "/bin/codehead".into(),
        "sandbox-bridge".into(),
        "/run/t.proxy".into(),
        "3128".into(),
        "--".into(),
        "claude".into(),
    ]));
    assert!(env.contains(&("HTTPS_PROXY".into(), "http://127.0.0.1:3128".into())));
    assert!(env.contains(&(MARK.into(), "os".into())));
}

#[test]
fn the_badge_warns_unless_sandboxed() {
    assert_eq!(Status::Os.badge(), "⛨ os");
    assert_eq!(Status::Off.badge(), "⚠ unsandboxed");
    assert_eq!(Status::Missing("bwrap not installed".into()).badge(), "⚠ unsandboxed");
}

/// A read path inside a hidden one: readable again, never writable.
#[test]
fn a_read_path_inside_a_hidden_one_reads_but_never_writes() {
    let root = temp("read");
    let other = root.join("other");
    let shared = other.join("shared");

    std::fs::create_dir_all(&shared).unwrap();

    let policy = Policy {
        hide: vec![other.clone()],
        read: vec![shared.clone()],
        ..Policy::default()
    };

    let profile = seatbelt::profile(&policy);
    let hide = profile.find(&format!(
        "(deny file-read* file-write* (subpath \"{}\"))",
        other.display()
    ));
    let read = profile.find(&format!("(allow file-read* (subpath \"{}\"))", shared.display()));
    let args: Vec<String> = bwrap::args(&policy)
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let tmpfs = args.iter().position(|arg| *arg == other.display().to_string());

    let bind = args.windows(3).position(|window| {
        window[0] == "--ro-bind" && window[1] == shared.display().to_string() && window[2] == window[1]
    });

    assert!(hide.is_some() && read.is_some() && hide < read, "{profile}");
    assert!(profile.contains(&format!("(deny file-write* (subpath \"{}\"))", shared.display())));
    assert!(tmpfs.is_some() && bind.is_some() && tmpfs < bind, "{args:?}");
}

/// Seatbelt: 0 Apple Event, 0 Launch Services open (both run programs outside); strict network: the proxy's port only.
#[test]
fn seatbelt_blocks_other_apps_and_other_localhost_ports() {
    let policy = Policy {
        network: Network::Proxy(Endpoint::Tcp(4100)),
        ..Policy::default()
    };

    let profile = seatbelt::profile(&policy);

    assert!(profile.contains("(deny appleevent-send)"));
    assert!(profile.contains("(deny lsopen)"));
    assert!(profile.contains("(remote ip \"localhost:4100\")"));
    assert!(!profile.contains("localhost:*"));
}

/// bwrap: its own session (0 TIOCSTI into a terminal outside), 0 process after the host.
#[test]
fn bwrap_runs_in_its_own_session_and_dies_with_its_parent() {
    let args: Vec<String> = bwrap::args(&Policy::default())
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    assert!(args.contains(&"--new-session".to_string()));
    assert!(args.contains(&"--die-with-parent".to_string()));
}

/// A build cache's sources: a plain write in Seatbelt (the bwrap layer: `bwrap_tests`).
#[test]
fn layered_paths_are_a_plain_write_in_seatbelt() {
    let root = temp("layered");
    let policy = Policy {
        layered: vec![root.clone()],
        ..Policy::default()
    };

    let shown = root.display().to_string();

    assert!(seatbelt::profile(&policy).contains(&format!("(allow file-read* file-write* (subpath \"{shown}\"))")));
}

/// A tools proxy: the bridge serves its socket on `TOOLS_PORT`, the harness's Bash goes there.
#[test]
fn a_tools_proxy_gets_its_own_bridge_port() {
    let backend = Backend::Bwrap("/usr/bin/bwrap".into());
    let policy = Policy {
        network: Network::Proxy(Endpoint::Unix("/run/t.proxy".into())),
        tools: Some("/run/t-tools.proxy".into()),
        ..Policy::default()
    };

    let command = command(&backend, &policy, "claude", Path::new("/"), Path::new("/bin/codehead"));
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();

    assert!(args.ends_with(&[
        "/run/t.proxy".into(),
        "3128".into(),
        "--tools".into(),
        "/run/t-tools.proxy".into(),
        "3129".into(),
        "--".into(),
        "claude".into(),
    ]));
    assert_eq!(tools_port(&policy), Some(TOOLS_PORT));
    assert_eq!(tools_port(&Policy { tools: None, ..policy }), Some(BRIDGE_PORT));
}

/// The sandbox's git config comes after the one of codehead's env: index FIRST on, the count covers both.
#[test]
fn git_config_pairs_follow_the_existing_ones() {
    let pairs = vec![("core.hooksPath".to_string(), "/hooks".to_string())];

    let env = git_config_env(&pairs, 2);

    assert_eq!(
        env,
        [
            ("GIT_CONFIG_KEY_2".to_string(), "core.hooksPath".to_string()),
            ("GIT_CONFIG_VALUE_2".to_string(), "/hooks".to_string()),
            ("GIT_CONFIG_COUNT".to_string(), "3".to_string()),
        ]
    );
    assert_eq!(git_config_env(&[], 0), []);
}

/// Seatbelt: the setuid `/bin/ps` by its path starts outside the sandbox; 0 other program does.
#[test]
fn seatbelt_starts_setuid_tools_outside_the_sandbox() {
    let profile = seatbelt::profile(&Policy::default());

    assert!(profile.contains("(allow process-exec (with no-sandbox) (literal \"/bin/ps\"))"));
    assert!(profile.contains("(allow process-exec (with no-sandbox) (literal \"/usr/bin/top\"))"));
    assert_eq!(profile.matches("no-sandbox").count(), 2);
}

/// macOS refuses a setuid exec in Seatbelt: `/bin/ps` by its path runs all the same.
#[test]
fn seatbelt_runs_system_ps_by_its_path() {
    if !cfg!(target_os = "macos") || skip_nested("seatbelt ps") {
        return;
    }

    let output = Command::new("/usr/bin/sandbox-exec")
        .arg("-p")
        .arg(seatbelt::profile(&Policy::default()))
        .args(["/bin/ps", "-o", "pid=", "-p", "1"])
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout).trim(), "1");
}

/// An agent that ran `nvim` left an nvim.log in the owner's checkout.
#[test]
fn a_sandboxed_nvim_writes_0_log_into_the_checkout() {
    let backends = [Backend::Bwrap("bwrap".into()), Backend::Seatbelt("sandbox-exec".into())];

    for backend in backends {
        let command = command(&backend, &Policy::default(), "nvim", Path::new("/"), Path::new("/x"));
        let log = command.get_envs().find(|(key, _)| *key == "NVIM_LOG_FILE");

        assert_eq!(log, Some(("NVIM_LOG_FILE".as_ref(), Some("/dev/null".as_ref()))));
    }
}
