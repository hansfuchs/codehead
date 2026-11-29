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
