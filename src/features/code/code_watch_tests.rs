//! The live view over the real editors.

use super::*;
use crate::engine::editor_link::News;
use crate::features::code::code_real_editor_tests::{AREA, Open, pause, with_both};

fn status(open: &Open) -> String {
    let screen = open.screen();

    screen.lines().rev().take(3).collect::<Vec<_>>().join("\n")
}

fn press(open: &Open, code: KeyCode, modifiers: KeyModifiers) {
    open.press(KeyEvent::new(code, modifiers));
}

/// An agent works in the checkout, the owner watches from line 5 of `a.txt`.
fn watched(open: &Open) {
    open.tell(News::Started { dir: open.dir.clone() });
    press(open, KeyCode::Char('w'), KeyModifiers::ALT);
}

/// An edit of line 30 in `b.txt` is on show.
fn shows(open: &Open) -> String {
    open.claim("b.txt");
    open.edit("b.txt", "line 30", "the agent's 30");
    open.until("the agent's 30")
}

#[test]
fn the_view_opens_the_edit_and_a_key_brings_the_owner_back() {
    with_both("watch", |bin, open| {
        watched(open);
        let waits = open.until("its edits will show here");
        let shown = shows(open);

        // 0 text mode: the key only returns
        open.types("x");
        let back = open.until("line 5");

        pause();
        let kept = open.screen();

        assert!(waits.contains("its edits will show here"), "{bin}\n{waits}");
        assert!(shown.contains("the agent's 30"), "{bin}\n{shown}");
        assert!(
            back.contains("a.txt") && !back.contains("the agent's 30"),
            "{bin}\n{back}"
        );
        assert!(kept.contains("line 5"), "{bin}: the key changed nothing\n{kept}");
    });
}

#[test]
fn a_key_in_insert_mode_lands_and_the_view_is_gone() {
    with_both("watch-insert", |bin, open| {
        open.types("I");
        pause();
        watched(open);
        let shown = shows(open);

        open.types("Z");
        let back = open.until("Zline 5");

        assert!(shown.contains("the agent's 30"), "{bin}\n{shown}");
        assert!(back.contains("Zline 5"), "{bin}\n{back}");
    });
}

#[test]
fn enter_opens_the_place_in_the_owners_editor() {
    with_both("watch-enter", |bin, open| {
        watched(open);
        shows(open);
        press(open, KeyCode::Enter, KeyModifiers::NONE);

        let started = Instant::now();
        let mut frames = vec![open.screen()];

        while started.elapsed() < Duration::from_secs(1) {
            frames.push(open.screen());
            std::thread::sleep(Duration::from_millis(2));
        }

        let mine = open.screen();
        let flash = frames.iter().find(|frame| !frame.contains("the agent's 30"));

        assert!(flash.is_none(), "{bin}: the owner's old file flashed\n{flash:?}");
        assert!(open.with(|session| session.watch.is_none()), "{bin}");
        assert!(mine.contains("the agent's 30"), "{bin}\n{mine}");
    });
}

#[test]
fn typing_before_the_1st_edit_means_stay() {
    with_both("watch-stay", |bin, open| {
        watched(open);
        open.until("its edits will show here");
        open.types("Iown ^");
        open.claim("b.txt");
        open.edit("b.txt", "line 30", "the agent's 30");
        pause();

        let screen = open.until("own line 5");

        assert!(
            screen.contains("own line 5") && !screen.contains("the agent's"),
            "{bin}\n{screen}"
        );
        assert!(status(open).contains("KIRA"), "{bin}: the row still says it");
    });
}

#[test]
fn the_wheel_moves_the_view_not_the_editor_and_clicks_do_nothing() {
    with_both("watch-wheel", |bin, open| {
        watched(open);
        shows(open);

        let event = |kind| MouseEvent {
            kind,
            column: 10,
            row: 3,
            modifiers: KeyModifiers::NONE,
        };

        let taken = open.with(|session| {
            session.mouse(
                event(MouseEventKind::Down(ratatui::crossterm::event::MouseButton::Left)),
                AREA,
            );
            (0..12).for_each(|_| session.mouse(event(MouseEventKind::ScrollUp), AREA));
            session.watch.as_ref().is_some_and(|watch| watch.wheel.is_some())
        });

        let scrolled = open.until("line 2 ");

        assert!(taken, "{bin}");
        assert!(
            scrolled.contains("line 2 ") && scrolled.contains("b.txt"),
            "{bin}\n{scrolled}"
        );
    });
}
