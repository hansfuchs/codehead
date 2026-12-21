use super::*;

#[test]
fn auto_takes_helix_under_either_name_then_neovim() {
    assert_eq!(program("auto", |_| true), Some("hx"));
    assert_eq!(program("auto", |bin| bin != "hx"), Some("helix"));
    assert_eq!(program("auto", |bin| bin == "nvim"), Some("nvim"));
    assert_eq!(program("hx", |bin| bin == "helix"), Some("helix"));
    assert_eq!(program("hx", |bin| bin == "nvim"), None);
    assert_eq!(program("nvim", |bin| bin == "hx"), None);
}

#[test]
fn neovim_listens_on_a_socket_and_opens_through_it() {
    let editor = known("nvim", Path::new("/repo"), Some((Path::new("/repo/a.rs"), 3)));

    let opens = open_expression(Path::new("/repo/it's.rs"), 7);

    assert!(editor.socket.is_some());
    assert_eq!(editor.argv[1], "--listen");
    assert_eq!(editor.argv[3..], ["+3", "/repo/a.rs"]);
    assert_eq!(
        opens,
        "execute((&modified && !&hidden ? 'split' : 'edit') .. ' +7 ' .. fnameescape('/repo/it''s.rs'))"
    );
}

#[test]
fn helix_opens_on_the_file_else_its_picker() {
    let dir = Path::new("/repo");

    let picker = known("helix", dir, None);
    let file = known("hx", dir, Some((Path::new("/repo/a.rs"), 3)));

    assert_eq!(picker.argv, ["helix", "."]);
    assert_eq!(file.argv, ["hx", "/repo/a.rs:3"]);
    assert_eq!((file.name.as_str(), file.open), ("Helix", Open::Typed));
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
fn codehead_keeps_its_own_chords_of_the_editor() {
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    let host = |code, modifiers| crate::features::code::host_key(&KeyEvent::new(code, modifiers), 5);

    for letter in ['1', '5', 't', 'm'] {
        assert!(host(KeyCode::Char(letter), KeyModifiers::ALT), "alt+{letter}");
    }

    for number in 1..=5 {
        assert!(
            host(KeyCode::F(number), KeyModifiers::NONE),
            "F{number}: a tab, as elsewhere"
        );
    }

    assert!(
        host(KeyCode::Char('p'), KeyModifiers::CONTROL),
        "the sidebar's older key"
    );
    assert!(!host(KeyCode::Char('6'), KeyModifiers::ALT));
    assert!(!host(KeyCode::Char('t'), KeyModifiers::NONE));
    assert!(!host(KeyCode::F(6), KeyModifiers::NONE), "0 tab 6");

    for (code, modifiers) in [
        (KeyCode::Char('i'), KeyModifiers::CONTROL),
        (KeyCode::Char('n'), KeyModifiers::CONTROL),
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

    let editor = known("nvim", Path::new("/repo"), None);

    assert!(no_remote(&editor).contains("long path"));
}
