use super::*;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-sandbox-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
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

/// A read path inside a hidden one: readable again, never writable (Seatbelt: the last match
/// wins, so it comes after the hide; bwrap: a read-only bind over the tmpfs).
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
