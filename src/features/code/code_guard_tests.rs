use super::*;
use crate::engine::editor_link::Answer;
use crate::features::code::code_real_editor_tests::{Open, pause, with_both};
use crate::features::code::locks::Locks;

fn control(letter: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(letter), KeyModifiers::CONTROL)
}

fn plain(letter: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(letter), KeyModifiers::NONE)
}

#[test]
fn in_a_locked_file_only_motions_have_a_key_of_codeheads() {
    assert_eq!(motion(&plain('j'), false), Some(Private::Down));
    assert_eq!(motion(&plain('j'), true), None);
    assert_eq!(motion(&control('d'), true), Some(Private::PageDown));

    for letter in ['d', 'x', 'i', 'p', ':', '|', 'u'] {
        assert_eq!(motion(&plain(letter), false), None, "{letter}");
    }
}

#[test]
fn a_list_closes_with_a_pick_or_esc() {
    assert!(closes_list(&KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT)));
    assert!(closes_list(&control('v')));
    assert!(!closes_list(&plain('v')));
}

#[test]
fn zero_locks_guard_nothing() {
    assert!(!Locks::new().guards(Path::new("/repo")));
}

fn enter(open: &Open) {
    open.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
}

/// `b.txt` is an agent's, the cursor is in the owner's `a.txt`.
fn with_helix(name: &str, test: impl Fn(&Open)) {
    with_both(name, |bin, open| {
        if bin == "hx" {
            open.types("j");
            pause();
            test(open);
        }
    });
}

/// `jk` leaves insert mode without esc: what follows can be in another file.
#[test]
fn a_remap_out_of_insert_mode_leads_zero_keys_into_a_locked_file() {
    with_helix("remap", |open| {
        std::fs::write(open.file("owner.toml"), "[keys.insert]\nj = { k = \"normal_mode\" }\n").unwrap();
        let written = open.with(|session| session.worn.as_mut().unwrap().write());

        open.types(":config-reload");
        enter(open);
        pause();

        let locked = open.claim("b.txt");

        open.types("ggIfree jk");
        let free = open.until("free line 1");

        pause();

        open.types("gnx");
        open.types("d");
        pause();
        let other = open.screen();

        assert!(written && locked == Answer::Locked);
        assert!(free.contains("free line 1"), "{free}");
        assert!(other.contains("b.txt") && !other.contains("[+]"), "{other}");
    });
}

/// In a prompt and a list of the owner's file every letter lands at once; a replayed macro does not start.
#[test]
fn prompts_and_lists_keep_their_keys_beside_a_lock() {
    with_helix("prompts", |open| {
        let locked = open.claim("b.txt");
        let started = Instant::now();

        open.types(":pwd and more");
        let prompt = open.until(":pwd and more");
        let quick = started.elapsed();

        open.types("^ fowner");
        let list = open.until("owner");

        open.types("^q");
        pause();
        let macros = open.screen();

        assert_eq!(locked, Answer::Locked);
        assert!(prompt.contains(":pwd and more"), "{prompt}");

        // 13 keys that each wait for Helix's answer (400 ms) take 5 s
        assert!(quick < Duration::from_millis(2500), "{quick:?}");
        assert!(list.contains("owner"), "{list}");
        assert!(!macros.contains("Register ["), "{macros}");
    });
}
