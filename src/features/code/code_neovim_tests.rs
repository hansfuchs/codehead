use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::features::code::editors::editor_for;
use crate::features::code::session::Session;

fn types(session: &mut Session, keys: &str) {
    for typed in keys.chars() {
        let code = if typed == '^' {
            KeyCode::Esc
        } else {
            KeyCode::Char(typed)
        };

        session.key(KeyEvent::new(code, KeyModifiers::NONE));
    }

    std::thread::sleep(Duration::from_millis(200));
}

/// A real Neovim on line 2 of `a.txt` in DIR; None: 0 Neovim on this machine.
fn neovim(dir: &Path) -> Option<(Session, PathBuf)> {
    let mut editor = editor_for("nvim", dir, Some((Path::new("a.txt"), 2)))?;
    let socket = editor.socket.clone().expect("a socket");
    let homes = ["XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME"];

    editor.argv.splice(
        0..0,
        std::iter::once("env".to_string()).chain(homes.map(|home| format!("{home}={}", dir.display()))),
    );

    let session = Session::start(dir, editor, 60, 10).expect("a pty");
    let started = Instant::now();

    while know(&socket).place.is_none() && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }

    Some((session, socket))
}

#[test]
fn a_running_neovim_is_asked_saved_and_reloaded() {
    let dir = crate::infra::fixture::temp_dir("neovim-know");
    let file = dir.join("a.txt");

    std::fs::write(&file, "line 1\nline 2\nline 3\n").unwrap();

    let Some((mut session, socket)) = neovim(&dir) else {
        return;
    };

    let cursor = know(&socket);

    types(&mut session, "Vj");
    let selected = know(&socket).place.expect("a place");

    types(&mut session, "^imine");
    let edited = know(&socket).unsaved;
    let saved = save(&socket);

    types(&mut session, "^");
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(&file, "an agent's\n").unwrap();

    let check = || {
        sync(
            &socket,
            &Sync {
                check: true,
                ..Sync::default()
            },
        )
    };

    check();
    let text = || evaluate(&socket, "getline(1)", ANSWER).unwrap();
    let reloaded = text();

    types(&mut session, "ix^");
    std::fs::write(&file, "newer\n").unwrap();
    let synced = check().expect("an answer");
    let kept = text();

    session.stop(true);

    assert_eq!(
        cursor.place,
        Some(Place {
            file: "a.txt".into(),
            first: 2,
            last: 2,
            text: String::new(),
        })
    );
    assert_eq!(cursor.unsaved, Some(vec![]));
    assert_eq!(
        (selected.first, selected.last, selected.text.as_str()),
        (2, 3, "line 2\nline 3")
    );
    assert_eq!(edited, Some(vec!["a.txt".to_string()]));
    assert_eq!(saved, Some(vec![]));
    assert_eq!(reloaded.trim(), "an agent's");
    assert_eq!(synced.kept.len(), 1);
    assert!(kept.contains('x') && !kept.contains("newer"), "{kept}");
}
