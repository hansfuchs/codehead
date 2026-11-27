use super::{Target, codehead_line, quote};

#[test]
fn a_target_parses_with_its_port_and_refuses_an_option() {
    assert_eq!(
        Target::parse("me@box:2222"),
        Ok(Target {
            host: "me@box".into(),
            port: Some(2222),
            options: Vec::new(),
        })
    );
    assert_eq!(Target::parse("box").map(|target| target.port), Ok(None));
    assert!(Target::parse("-oProxyCommand=x").is_err());
    assert!(Target::parse("box$(id)").is_err());
}

#[test]
fn git_urls_name_the_port_only_when_set() {
    let plain = Target::parse("me@box").unwrap();
    let ported = Target::parse("me@box:2222").unwrap();

    assert_eq!(plain.git_url("/srv/clone"), "me@box:/srv/clone");
    assert_eq!(ported.git_url("/srv/clone"), "ssh://me@box:2222/srv/clone");
}

#[test]
fn box_arguments_reach_the_shell_quoted() {
    assert_eq!(quote("tail"), "tail");
    assert_eq!(quote("it's"), r"'it'\''s'");
    assert_eq!(quote(""), "''");
    assert!(codehead_line(&["remote", "tail", "a b"]).ends_with("exec codehead remote tail 'a b'"));
}

#[test]
fn the_target_comes_last_after_the_options() {
    let args = Target::parse("me@box:2222").unwrap().args();

    assert!(args.contains(&"BatchMode=yes".to_string()));
    assert_eq!(args.last().map(String::as_str), Some("me@box"));
    assert!(args.windows(2).any(|window| window[0] == "-p" && window[1] == "2222"));
}
