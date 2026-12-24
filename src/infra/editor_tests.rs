use super::*;

#[test]
fn args_per_editor_kind() {
    let worktree = Path::new("/w");

    let strings = |args: Vec<OsString>| {
        args.iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
    };

    assert_eq!(
        strings(args_at(Kind::VsCode, worktree, "src/a.rs", 12)),
        ["/w", "-g", "/w/src/a.rs:12"]
    );
    assert_eq!(
        strings(args_at(Kind::Zed, worktree, "src/a.rs", 12)),
        ["/w", "/w/src/a.rs:12"]
    );
    assert_eq!(
        strings(args_at(Kind::JetBrains, worktree, "src/a.rs", 12)),
        ["--line", "12", "/w/src/a.rs"]
    );
    assert_eq!(
        strings(args_at(Kind::Terminal, worktree, "src/a.rs", 12)),
        ["+12", "/w/src/a.rs"]
    );
    assert_eq!(kind_of(Path::new("/usr/local/bin/cursor")), Kind::VsCode);
    assert_eq!(kind_of(Path::new("rustrover")), Kind::JetBrains);
    assert_eq!(kind_of(Path::new("hx")), Kind::Other);
    assert!(!Kind::Other.in_terminal() && Kind::Terminal.in_terminal());
}

#[test]
fn the_terminal_editor_keeps_its_own_arguments() {
    let with = |visual: &'static str, editor: &'static str| {
        terminal_command(move |name| Some(if name == "VISUAL" { visual } else { editor }.to_string()))
    };

    assert_eq!(
        with("emacsclient -t", "vi"),
        ("emacsclient".to_string(), vec!["-t".to_string()])
    );
    assert_eq!(with("  ", "nano -w").0, "nano");
    assert!(["nvim", "vi"].contains(&with("", "").0.as_str()));
}
