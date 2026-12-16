use super::*;

#[test]
fn flow_session_path_swaps_slashes() {
    let file = flow_session(Path::new("/state"), Path::new("/home/me/repo"));

    assert_eq!(file, Path::new("/state/flow/sessions/__home__me__repo"));
}

#[test]
fn only_flow_resumes() {
    let hx = known("hx", Path::new("/repo"), None);

    assert!(!resumes(&hx, Path::new("/repo")));
}

#[test]
fn flow_restores_its_session_unless_a_file_asks() {
    let dir = Path::new("/repo");

    let plain = flow(dir, None, None);
    let at = flow(dir, Some("/repo/src/main.rs:12".into()), None);

    assert_eq!(plain.argv, ["flow", "--project", "/repo", "--restore-session"]);
    assert_eq!(at.argv, ["flow", "--project", "/repo", "/repo/src/main.rs:12"]);
    assert_eq!(at.open, Open::Restart);
}

#[test]
fn neovim_listens_on_a_socket_and_opens_through_it() {
    let editor = known("nvim", Path::new("/repo"), Some((Path::new("/repo/a.rs"), 3)));
    let socket = editor.socket.clone().expect("a socket");

    let remote = remote_open(&socket, Path::new("/repo/it's.rs"), 7);

    assert_eq!(editor.argv[1], "--listen");
    assert_eq!(editor.argv[3..], ["+3", "/repo/a.rs"]);
    assert_eq!(
        remote[4],
        "execute((&modified && !&hidden ? 'split' : 'edit') .. ' +7 ' .. fnameescape('/repo/it''s.rs'))"
    );
}

#[test]
fn helix_opens_its_picker_without_a_file() {
    let editor = known("hx", Path::new("/repo"), None);

    assert_eq!(editor.argv, ["hx", "."]);
}

#[test]
fn off_and_a_missing_command_have_no_editor() {
    let dir = Path::new("/repo");

    assert_eq!(editor_for("off", dir, None), None);
    assert_eq!(editor_for("no-such-editor-xyz --flag", dir, None), None);
}

#[test]
fn a_command_line_runs_as_given() {
    let editor = editor_for("sh -c true", Path::new("/repo"), None).expect("sh on PATH");

    assert_eq!(editor.argv, ["sh", "-c", "true"]);
    assert_eq!(editor.name, "sh");
}

#[test]
fn a_flow_with_a_debug_socket_takes_files_while_it_runs() {
    let editor = flow(Path::new("/repo"), None, Some("/run/f.sock".into()));

    assert_eq!(
        editor.argv,
        [
            "flow",
            "--project",
            "/repo",
            "--debug-socket",
            "/run/f.sock",
            "--restore-session"
        ]
    );
    assert_eq!(editor.open, Open::Console);
}

#[test]
fn codehead_keeps_its_own_chords_of_the_editor() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let host = |code, modifiers| crate::features::code::host_key(&KeyEvent::new(code, modifiers), 5);

    for letter in ['1', '5', 't', 'm'] {
        assert!(host(KeyCode::Char(letter), KeyModifiers::ALT), "alt+{letter}");
    }

    assert!(host(KeyCode::F(1), KeyModifiers::NONE));
    assert!(
        host(KeyCode::Char('p'), KeyModifiers::CONTROL),
        "the sidebar's older key"
    );
    assert!(!host(KeyCode::Char('6'), KeyModifiers::ALT));
    assert!(!host(KeyCode::Char('t'), KeyModifiers::NONE));

    for (code, modifiers) in [
        (KeyCode::F(3), KeyModifiers::NONE),
        (KeyCode::Char('i'), KeyModifiers::CONTROL),
        (KeyCode::Esc, KeyModifiers::NONE),
        (KeyCode::Tab, KeyModifiers::NONE),
    ] {
        assert!(!host(code, modifiers), "{code:?}: the editor's");
    }
}

/// A temp dir with a long path: 0 socket (`bind` would fail), the restart path takes the files.
#[test]
fn a_path_too_long_for_a_socket_falls_back_to_a_restart() {
    let longest = format!("/{}", "a".repeat(102));

    assert!(fits_a_socket(Path::new(&longest)));
    assert!(std::os::unix::net::SocketAddr::from_pathname(&longest).is_ok());
    assert!(!fits_a_socket(Path::new(&format!("{longest}a"))));

    let editor = flow(Path::new("/repo"), None, None);

    assert_eq!(editor.open, Open::Restart);
    assert!(no_remote(&editor).contains("long path"));
}
