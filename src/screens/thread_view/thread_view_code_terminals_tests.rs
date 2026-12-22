use super::code_tab_tests::{echo_editor, menu, press, screen, view, wait_for};
use super::*;
use crate::screens::code_panes::Keys;

/// A view with an editor that has the keys.
fn coding(name: &str) -> View {
    let mut view = view(name);

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");

    view
}

fn alt(view: &mut View, letter: char) {
    press(view, KeyCode::Char(letter), KeyModifiers::ALT);
}

/// ctrl+t.
fn toggle(view: &mut View) {
    press(view, KeyCode::Char('t'), KeyModifiers::CONTROL);
}

fn type_line(view: &mut View, line: &str) {
    for letter in line.chars() {
        press(view, KeyCode::Char(letter), KeyModifiers::NONE);
    }

    press(view, KeyCode::Enter, KeyModifiers::NONE);
}

/// A click on the first cell of WORDS as they are drawn.
fn click(view: &mut View, words: &str) {
    let text = screen(view, 200);
    let (y, row) = text
        .lines()
        .enumerate()
        .find(|(_, row)| row.contains(words))
        .unwrap_or_else(|| panic!("{words} is not drawn:\n{text}"));
    let before = row.split(words).next().unwrap_or_default();

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: before.chars().count() as u16,
        row: y as u16,
        modifiers: KeyModifiers::NONE,
    });
}

fn end(view: &View) {
    crate::domain::terminals::end_in(&view.panes.code.dir);
}

#[test]
fn ctrl_t_goes_between_the_editor_and_a_shell_in_the_worktree() {
    let mut view = coding("terminal-keys");

    toggle(&mut view);
    type_line(&mut view, "echo here-$((40 + 2))");
    let text = wait_for(&mut view, 200, "here-42");

    assert!(text.contains("here-42"), "{text}");
    assert_eq!(view.code_keys(), Keys::Terminal);
    assert!(view.prompt.input.is_empty(), "0 key went into the prompt");

    toggle(&mut view);
    let text = screen(&mut view, 200);

    assert!(view.editor_keys());
    assert!(text.contains("here-42"), "the terminal stays beside the editor: {text}");

    end(&view);
}

#[test]
fn the_chat_and_the_terminals_stay_beside_the_editor_until_they_are_hidden() {
    let mut view = coding("terminal-chat");

    menu(&mut view, 'c');
    menu(&mut view, 't');
    screen(&mut view, 200);

    assert!(!view.panes.code.side.layout.chat.is_empty());
    assert!(!view.panes.code.side.layout.panel.is_empty());
    assert_eq!(view.code_keys(), Keys::Terminal);

    // from the terminal to the chat, which gives the keys back when it is hidden
    menu(&mut view, 'c');

    assert_eq!(view.code_keys(), Keys::Chat);

    menu(&mut view, 'c');

    assert_eq!(view.code_keys(), Keys::Terminal);
    assert!(!view.panes.code.side.chat);

    menu(&mut view, 't');
    screen(&mut view, 200);

    assert!(view.editor_keys());
    assert!(view.panes.code.side.layout.chat.is_empty() && view.panes.code.side.layout.panel.is_empty());

    end(&view);
}

#[test]
fn the_top_bar_toggles_the_panes_and_brings_the_owner_to_the_terminals() {
    let mut view = coding("terminal-chips");

    click(&mut view, " > chat ");

    assert_eq!(view.code_keys(), Keys::Chat);

    click(&mut view, " > chat ");

    assert!(view.editor_keys() && !view.panes.code.side.chat);

    toggle(&mut view);
    alt(&mut view, '2');
    let text = screen(&mut view, 200);

    assert!(!text.contains(" > chat "), "0 chat chip on the other tabs: {text}");

    click(&mut view, "> terminals 1");

    assert_eq!((view.panes.pane, view.code_keys()), (Pane::Code, Keys::Terminal));

    end(&view);
}

#[test]
fn the_small_menu_takes_clicks_and_letters_of_the_whole_one() {
    let mut view = coding("terminal-menu");

    alt(&mut view, 'm');
    let text = screen(&mut view, 200);

    for row in ["show the chat", "show the terminals", "all commands"] {
        assert!(text.contains(row), "{row}: {text}");
    }

    assert!(
        !text.contains("text to the chat"),
        "0 terminals: 0 rows for them: {text}"
    );

    click(&mut view, "show the terminals");

    assert_eq!(view.code_keys(), Keys::Terminal);
    assert!(!view.panes.code.side.menu_open());

    // alt still down: the menu's t, not the sidebar
    alt(&mut view, 'm');
    alt(&mut view, 't');

    assert!(view.editor_keys() && !view.threads_overlay.is_open());

    end(&view);
}

/// 2 panes on the screen, 1 has the keys: only that one says what its keys do.
#[test]
fn a_pane_without_the_keys_shows_no_key_hints() {
    let mut view = coding("terminal-hints");

    menu(&mut view, 'c');

    assert!(screen(&mut view, 200).contains("enter: send"));

    toggle(&mut view);
    let text = screen(&mut view, 200);

    assert!(!text.contains("enter: send"), "{text}");
    assert!(text.contains("ctrl+t: back to your file"), "{text}");

    end(&view);
}
