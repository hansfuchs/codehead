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
    assert_eq!(strings(args_dir(Kind::VsCode, worktree)), ["/w"]);
    assert_eq!(
        strings(args_at(Kind::Terminal, worktree, "src/a.rs", 12)),
        ["+12", "/w/src/a.rs"]
    );
    assert_eq!(kind_of(Path::new("/usr/local/bin/cursor")), Kind::VsCode);
    assert_eq!(kind_of(Path::new("rustrover")), Kind::JetBrains);
    assert_eq!(kind_of(Path::new("hx")), Kind::Other);
    assert_eq!(kind_of(Path::new("/usr/local/bin/flow")), Kind::Flow);
    assert_eq!(
        strings(args_at(Kind::Flow, worktree, "src/a.rs", 12)),
        ["--gui", "--project", "/w", "/w/src/a.rs:12"]
    );
    assert!(!Kind::Flow.in_terminal() && Kind::Terminal.in_terminal());
}
