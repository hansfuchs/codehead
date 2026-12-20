//! Trials of the lock with the real editors, minutes long: run them by hand after a change to the
//! guard, the claims or an editor's version (`cargo test trial -- --ignored --nocapture`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::code_real_editor_tests::{AREA, Open, lines, pause, with_both};
use crate::engine::editor_link::Answer;

const EDITS: usize = 200;

/// What an owner types: text, counts, half typed commands, registers, a macro, a search, undo.
const KEYS: [&str; 10] = [
    "ihello ^", "3j", "ge", "ggI", "two ^", "\"ayy", "2k", "oa line^", "u", "wdw",
];

/// KEYS 1 by 1 at a fast typist's speed, for ROUNDS.
fn type_rounds(open: &Open, rounds: usize) {
    for round in 0..rounds {
        for key in KEYS[round % KEYS.len()].chars() {
            open.types(&key.to_string());
            std::thread::sleep(Duration::from_millis(45));
        }
    }
}

fn text(open: &Open, name: &str) -> String {
    std::fs::read_to_string(open.file(name)).unwrap()
}

/// 200 edits of an agent beside the owner's keys leave the same text as the keys alone.
#[test]
#[ignore = "minutes long, by hand"]
fn trial_200_edits_lose_zero_keys() {
    let alone = std::cell::RefCell::new(std::collections::HashMap::new());

    with_both("trial-alone", |bin, open| {
        type_rounds(open, 200);
        open.save(bin);
        alone.borrow_mut().insert(bin, text(open, "a.txt"));
    });

    with_both("trial-beside", |bin, open| {
        let over = AtomicBool::new(false);

        let (edits, slowest) = std::thread::scope(|scope| {
            let agent = scope.spawn(|| agent_edits(open, &over));

            type_rounds(open, 200);
            over.store(true, Ordering::Relaxed);
            agent.join().unwrap()
        });

        open.types("^");
        open.done("b.txt");
        let unlocked = open.unlocked("b.txt");

        open.save(bin);
        println!("{bin}: {edits} edits, slowest question {slowest:?}");

        assert!(unlocked, "{bin}");
        assert_eq!(text(open, "a.txt"), alone.borrow()[bin], "{bin}");
    });
}

/// (edits, the slowest question).
fn agent_edits(open: &Open, over: &AtomicBool) -> (usize, Duration) {
    let mut slowest = Duration::ZERO;
    let mut edits = 0;

    while edits < EDITS && !over.load(Ordering::Relaxed) {
        let asked = Instant::now();
        let answer = open.claim("b.txt");

        slowest = slowest.max(asked.elapsed());

        if answer == Answer::Locked {
            open.edit("b.txt", "line", "LINE");
            edits += 1;
        }

        // every 5th edit ends a piece of work: the file opens and locks again
        if edits % 5 == 0 {
            open.done("b.txt");
        }

        std::thread::sleep(Duration::from_millis(120));
    }

    (edits, slowest)
}

/// 2 files of 1 name side by side in narrow splits, 1 of them locked: keys stop only there.
#[test]
#[ignore = "by hand"]
fn trial_same_names_in_a_split() {
    with_both("trial-split", |bin, open| {
        let other = open.file("a-rather-long-directory-name/under-another-one/a.txt");

        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, lines()).unwrap();

        open.types(":vs a-rather-long-directory-name/under-another-one/a.txt");
        open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        pause();

        let name = "a-rather-long-directory-name/under-another-one/a.txt";

        open.press(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        open.types("w");
        pause();

        let locked = open.claim(name);

        pause();
        open.types("ggIfree ^");
        pause();

        open.press(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        open.types("w");
        open.types("ggIstopped ^");
        pause();

        let screen = open.screen();

        assert_eq!(locked, Answer::Locked, "{bin}");
        assert!(screen.contains("free line 1"), "{bin} {screen}");
        assert!(!screen.contains("stopped"), "{bin} {screen}");
    });
}

fn click(open: &Open, column: u16, kind: MouseEventKind) {
    let event = MouseEvent {
        kind,
        column,
        row: 6,
        modifiers: KeyModifiers::NONE,
    };

    open.with(|session| session.mouse(event, AREA));
}

/// A click into a locked file beside the owner's, keys right after it.
#[test]
#[ignore = "by hand"]
fn trial_a_click_into_a_locked_file() {
    with_both("trial-click", |bin, open| {
        open.types(":vs b.txt");
        open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        pause();
        open.press(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
        open.types("w");
        pause();

        let locked = open.claim("b.txt");

        pause();

        for column in [10, 70, 10, 70] {
            click(open, column, MouseEventKind::Down(MouseButton::Left));
            click(open, column, MouseEventKind::Up(MouseButton::Left));
            open.types("ikey ^");

            // esc and a click in 1 read are an alt+click to Neovim
            pause();
        }

        open.types("^");
        open.done("b.txt");
        let unlocked = open.unlocked("b.txt");

        open.types(":wa");
        open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        std::thread::sleep(Duration::from_millis(600));

        let mine = text(open, "a.txt");

        assert_eq!(locked, Answer::Locked, "{bin}");
        assert!(unlocked, "{bin}");
        assert_eq!(text(open, "b.txt"), lines(), "{bin}: the locked file");
        assert_eq!(mine.matches("key ").count(), 2, "{bin}: {mine}");
    });
}

/// An agent that hangs, or whose host was killed, never says it is done: its file opens by itself,
/// in the editor too.
#[test]
#[ignore = "a minute long, by hand"]
fn trial_an_agent_that_goes_silent() {
    with_both("trial-silent", |bin, open| {
        let locked = open.claim("b.txt");
        let started = Instant::now();

        open.edit("b.txt", "line 1\n", "from the agent\n");
        std::thread::sleep(Duration::from_secs(26));

        let early = open.unlocked("b.txt");
        let opened = early || open.unlocked("b.txt");
        let took = started.elapsed();

        open.types(if bin == "hx" { ":o b.txt" } else { ":e b.txt" });
        open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        open.until("from the agent");
        open.types("ggImine ^");

        let screen = open.until("mine from the agent");

        assert_eq!(locked, Answer::Locked, "{bin}");
        assert!(
            opened && took > Duration::from_secs(29) && took < Duration::from_secs(34),
            "{bin} {took:?}"
        );
        assert!(screen.contains("mine from the agent"), "{bin} {screen}");
    });
}
