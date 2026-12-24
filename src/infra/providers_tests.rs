use super::{Job, Op, env, target_of};

#[test]
fn a_script_gets_the_amp_contract() {
    let job = Job {
        thread: "t1".into(),
        image: "node:22".into(),
        snapshot: "repo-abc".into(),
    };

    let vars = env(Op::Spawn, &job);

    assert!(vars.contains(&("OP", "spawn".into())));
    assert!(vars.contains(&("THREAD_ID", "t1".into())));
    assert!(vars.contains(&("IMAGE", "node:22".into())));
    assert!(vars.contains(&("SNAPSHOT", "repo-abc".into())));
}

#[test]
fn the_spawn_target_is_the_last_line() {
    let target = target_of("booting…\nready\nuser@1.2.3.4:2222\n\n").unwrap();

    assert_eq!(target.host, "user@1.2.3.4");
    assert_eq!(target.port, Some(2222));
    assert!(target_of("").is_err());
    assert!(target_of("box; rm -rf /").is_err());
}

#[test]
fn a_provider_name_is_never_a_path() {
    assert!(super::script("../x").is_err());
    assert!(super::script(".hidden").is_err());
}

#[test]
fn a_box_behind_a_gateway_comes_with_its_ssh_options() {
    let target = target_of(r#"{"target": "sandbox@gateway.example", "options": ["ProxyCommand=gw %h"]}"#).unwrap();

    assert_eq!(target.host, "sandbox@gateway.example");
    assert_eq!(target.options, vec!["ProxyCommand=gw %h".to_string()]);
    assert!(
        target
            .args()
            .windows(2)
            .any(|pair| pair[0] == "-o" && pair[1] == "ProxyCommand=gw %h")
    );
}

/// A helper that keeps the pipes open: the answer comes with the script's end, not the helper's.
#[test]
fn a_helper_left_behind_does_not_hold_the_answer() {
    let dir = crate::infra::fixture::temp_dir("provider-helper");
    let path = dir.join("box");

    std::fs::write(
        &path,
        "#!/bin/sh\nsleep 30 &\necho me@box\n[ $OP = spawn ] || { echo no >&2; exit 3; }\n",
    )
    .unwrap();

    std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();

    let started = std::time::Instant::now();
    let run = |op| super::run_script(&path, "box", op, &Job::default());
    let (spawned, deleted) = (run(Op::Spawn), run(Op::Delete));

    assert_eq!(spawned.as_deref(), Ok("me@box\n"));
    assert_eq!(deleted, Err("provider box delete (exit code 3): no".to_string()));
    assert!(started.elapsed().as_secs() < 20);
}
