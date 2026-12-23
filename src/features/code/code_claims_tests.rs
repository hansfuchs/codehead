//! The locks with the real editors.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::*;
use crate::features::code::code_real_editor_tests::{AREA, lines, pause, with_both};

#[test]
fn a_locked_file_takes_zero_text_and_shows_the_agents() {
    with_both("locked", |bin, open| {
        let locked = open.claim("a.txt");

        pause();
        open.types("xiabc^ddp");
        open.with(|session| session.paste("pasted"));

        open.with(|session| {
            session.mouse(
                MouseEvent {
                    kind: MouseEventKind::Down(MouseButton::Middle),
                    column: 10,
                    row: 3,
                    modifiers: KeyModifiers::NONE,
                },
                AREA,
            );
        });

        pause();

        let typed = open.screen();

        open.edit("a.txt", "line 5", "the agent's 5");
        let shown = open.until("the agent's 5");

        open.done("a.txt");
        let unlocked = open.unlocked("a.txt");

        open.types("^ggImine ^");
        open.save(bin);
        let text = std::fs::read_to_string(open.file("a.txt")).unwrap();

        assert_eq!(locked, Answer::Locked, "{bin}");
        assert!(typed.contains("line 4") && typed.contains("line 5"), "{bin} {typed}");
        assert!(!typed.contains("pasted") && !typed.contains("abc"), "{bin} {typed}");
        assert!(shown.contains("the agent's 5"), "{bin} {shown}");
        assert!(unlocked, "{bin}");
        assert_eq!(
            text,
            format!("mine {}", lines().replace("line 5\n", "the agent's 5\n")),
            "{bin}"
        );
    });
}

#[test]
fn the_file_with_the_cursor_or_unsaved_text_is_the_owners() {
    with_both("owner", |bin, open| {
        open.types("j");
        let here = open.claim("a.txt");
        let behind = open.claim("b.txt");

        open.types("ix");

        // while the owner types, the last answer holds; a busy machine: the editor's new state comes later
        std::thread::sleep(Duration::from_millis(1200));

        let unsaved = (0..20)
            .map(|_| {
                pause();
                open.claim("a.txt")
            })
            .find(|answer| *answer != wait(Why::Here));

        let yes = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);

        open.press(yes);
        pause();

        let granted = (0..20).any(|_| {
            pause();
            open.claim("a.txt") == Answer::Locked
        });

        let saved = std::fs::read_to_string(open.file("a.txt")).unwrap();

        assert_eq!(here, wait(Why::Here), "{bin}");
        assert_eq!(behind, Answer::Locked, "{bin}");
        assert_eq!(unsaved, Some(wait(Why::Unsaved)), "{bin}");
        assert!(granted, "{bin}");
        assert!(saved.contains("xline 6"), "{bin} {saved}");
    });
}

#[test]
fn ctrl_enter_takes_a_locked_file_back() {
    with_both("back", |bin, open| {
        open.claim("a.txt");
        pause();
        open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));

        let back = open.unlocked("a.txt");

        open.types("ggimine ^");
        open.save(bin);
        let text = std::fs::read_to_string(open.file("a.txt")).unwrap();

        assert!(back, "{bin}");
        assert!(text.starts_with("mine line 1"), "{bin} {text}");
    });
}

/// The owner types in `a.txt` while an agent edits `b.txt` all the time: 0 key is lost.
#[test]
fn typing_beside_an_agent_loses_zero_keys() {
    with_both("beside", |bin, open| {
        open.types("ggi");
        let mut expected = String::new();

        for round in 0..20 {
            let word = format!("w{round} ");

            open.claim("b.txt");
            open.types(&word);
            open.edit("b.txt", "line", "LINE");
            open.types("ok ");
            expected.extend([word.as_str(), "ok "]);
            std::thread::sleep(Duration::from_millis(60));
        }

        // Helix reads a file behind the cursor's again in normal mode only
        open.types("^");
        open.done("b.txt");
        let unlocked = open.unlocked("b.txt");

        open.save(bin);
        let text = std::fs::read_to_string(open.file("a.txt")).unwrap();

        assert!(unlocked, "{bin}");
        assert_eq!(text, format!("{expected}{}", lines()), "{bin}");
    });
}

#[test]
fn a_file_a_command_wrote_shows_after_the_turn() {
    with_both("shell", |bin, open| {
        open.tell(News::Started { dir: open.dir.clone() });
        std::thread::sleep(Duration::from_millis(1100));
        std::fs::write(open.file("a.txt"), "from a shell\n").unwrap();
        open.tell(News::Ended);

        let shown = open.until("from a shell");

        assert!(shown.contains("from a shell"), "{bin} {shown}");
    });
}

#[test]
fn a_file_in_zero_editors_is_free() {
    let dir = crate::infra::fixture::temp_dir("claims-free");

    let answer = handle(Message {
        thread: "t".into(),
        agent: "KIRA".into(),
        news: News::Claim {
            file: dir.join("a.txt"),
        },
    });

    assert_eq!(answer, Answer::Free);
}
