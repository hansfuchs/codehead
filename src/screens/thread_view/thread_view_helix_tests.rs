use super::code_tab_tests::{echo_editor, press, screen, view, wait_for};
use super::*;
use crate::features::code::{Editor, Open};

/// The echo editor under Helix's name in checkout DIR, which brings a config of its own.
fn helix_on_a_config(dir: &Path) -> Editor {
    use std::os::unix::fs::PermissionsExt;

    let bin = dir.join("hx");
    let script = format!("#!/bin/sh\n{}\n", echo_editor().argv[2]);

    std::fs::create_dir_all(dir.join(".helix")).unwrap();
    std::fs::write(dir.join(".helix/languages.toml"), "command = \"./x\"").unwrap();
    std::fs::write(&bin, script).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

    Editor {
        name: "Helix".into(),
        argv: vec![bin.display().to_string()],
        open: Open::Typed,
        socket: None,
    }
}

#[test]
fn a_repos_helix_config_waits_for_alt_1_on_its_question() {
    let mut view = view("config");
    let editor = helix_on_a_config(&view.panes.code.dir);

    view.prompt.input.set_text("half a task");
    view.start_editor(editor);
    let asked = screen(&mut view, 200);

    assert!(asked.contains(".helix/languages.toml: new or changed"), "{asked}");
    assert!(asked.contains("alt+1: allow + start Helix"), "{asked}");
    assert!(!view.code_shown());

    // from another tab alt+1 shows the question: the owner never says yes to what they can't see
    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(!view.code_shown());
    assert!(screen(&mut view, 200).contains("new or changed"));

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    let started = wait_for(&mut view, 200, "ready");

    assert!(started.contains("ready") && view.editor_keys(), "{started}");
    assert_eq!(view.prompt.input.text(), "half a task");
}

/// A narrow pane wraps the question: the key that answers it stays on the screen.
#[test]
fn the_question_fits_a_narrow_terminal() {
    let mut view = view("narrow-config");
    let editor = helix_on_a_config(&view.panes.code.dir);

    view.start_editor(editor);
    let asked = screen(&mut view, 70);

    assert!(asked.contains("start Helix"), "{asked}");
}

#[test]
fn helix_hears_once_of_files_an_agent_changed() {
    let mut view = view("reload");
    let now = crate::engine::now_ms();

    view.start_editor(Editor {
        open: Open::Typed,
        ..echo_editor()
    });
    wait_for(&mut view, 200, "ready");

    // a turn from before the editor's start: it read the files since
    view.panes.code.edits_ended = now - 60_000;

    // the toast, not the result: that is true too when another test's editor ended
    view.poll_code();

    assert!(view.toast.is_none());

    view.panes.code.edits_ended = now + 60_000;
    let hinted = view.poll_code();
    let toast = view.toast.take().map_or_else(String::new, |(text, _)| text);

    assert!(hinted && toast.contains(":reload-all"), "{toast}");

    view.poll_code();

    assert!(view.toast.is_none(), "once per turn");
}
