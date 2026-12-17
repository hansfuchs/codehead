use super::*;
use crate::features::code::Editor;

#[test]
fn an_editor_without_a_remote_takes_0_file() {
    let editor = Editor {
        name: "sh".into(),
        argv: vec!["sh".into(), "-c".into(), "sleep 1".into()],
        open: Open::Manual,
        socket: None,
    };
    let session = Session::start(Path::new("/"), editor, 20, 4).expect("a pty");

    assert!(!open(&session, Path::new("/repo/a.rs"), 1, "a.rs:1"));
}
