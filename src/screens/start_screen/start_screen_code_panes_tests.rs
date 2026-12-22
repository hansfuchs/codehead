use super::*;
use crate::screens::code_panes::{Keys, Step};
use std::time::{Duration, Instant};

const WIDTH: u16 = 200;

/// The code tab with an editor that shows what is typed.
fn coding(tag: &str) -> App {
    let mut app = test_app();

    app.code_tab.dir = crate::infra::fixture::temp_dir(tag);
    crate::features::code::keep_all();

    app.code_tab.resolve = |_, _| {
        Some(crate::features::code::Editor {
            name: "echo".into(),
            argv: ["sh", "-c", "printf code-ready; cat"].map(String::from).to_vec(),
            open: crate::features::code::Open::Restart,
            socket: None,
        })
    };

    app.open_code_tab();
    wait_for(&mut app, "code-ready");

    app
}

/// The screen once it holds WANT (10 s at most: a loaded test machine).
fn wait_for(app: &mut App, want: &str) -> String {
    let started = Instant::now();

    loop {
        let text = drawn(app, WIDTH, 40);

        if text.contains(want) || started.elapsed() > Duration::from_secs(10) {
            assert!(text.contains(want), "0 `{want}`:\n{text}");
            return text;
        }

        std::thread::sleep(Duration::from_millis(20));
    }
}

fn alt(app: &mut App, letter: char) {
    key(app, KeyCode::Char(letter), KeyModifiers::ALT);
}

/// ctrl+t.
fn toggle(app: &mut App) {
    key(app, KeyCode::Char('t'), KeyModifiers::CONTROL);
}

fn press(app: &mut App, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

/// A click on the first cell of WORDS as they are drawn.
fn click(app: &mut App, words: &str) {
    let text = wait_for(app, words);
    let (y, row) = text.lines().enumerate().find(|(_, row)| row.contains(words)).unwrap();
    let before = row.split(words).next().unwrap_or_default();

    press(app, before.chars().count() as u16, y as u16);
}

fn end(app: &App) {
    crate::domain::terminals::end_in(&app.code_tab.dir);

    let _ = std::fs::remove_dir_all(&app.code_tab.dir);
}

#[test]
fn ctrl_t_goes_to_a_shell_in_the_checkout_and_leaves_the_draft_alone() {
    let mut app = coding("start-terminal");

    alt(&mut app, 'm');
    alt(&mut app, 'c');
    type_text(&mut app, "merge the loops");
    toggle(&mut app);
    type_text(&mut app, "echo here-$((40 + 2))");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let text = wait_for(&mut app, "here-42");

    assert_eq!(app.code_keys(), Keys::Terminal);
    assert_eq!(app.compose.prompt.text(), "merge the loops");
    assert!(text.contains("New thread") && text.contains("TERMINAL"), "{text}");
    assert!(!text.contains("esc: back to your file"), "the form has 0 keys: {text}");

    // esc is the shell's, alt+1 is the editor
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert_eq!(app.code_keys(), Keys::Terminal);

    alt(&mut app, '1');

    assert!(app.editor_keys() && app.form_shown());

    end(&app);
}

#[test]
fn a_press_gives_a_pane_the_keys() {
    let mut app = coding("start-terminal-mouse");

    toggle(&mut app);
    alt(&mut app, 'm');
    alt(&mut app, 'c');
    drawn(&mut app, WIDTH, 40);

    assert!(app.form_keys());

    let layout = app.code_tab.side.layout;

    press(&mut app, layout.panel.x + 4, layout.panel.y + 4);

    assert_eq!(app.code_keys(), Keys::Terminal);

    press(&mut app, layout.editor.x + 4, layout.editor.y + 4);

    assert!(app.editor_keys());

    let prompt = app.compose.prompt.area();

    press(&mut app, prompt.x + 1, prompt.y);

    assert!(app.form_keys());

    end(&app);
}

#[test]
fn the_chips_toggle_the_panes_and_bring_the_owner_from_another_tab() {
    let mut app = coding("start-terminal-chips");

    click(&mut app, "> new thread");

    assert!(app.form_keys());

    click(&mut app, "> new thread");

    assert!(app.editor_keys() && !app.form_shown());

    toggle(&mut app);
    app.switch_tab(Tab::Merge);
    let text = drawn(&mut app, WIDTH, 40);

    assert!(!text.contains("> new thread"), "0 form chip on the other tabs: {text}");

    click(&mut app, "> terminals 1");

    assert_eq!((app.tab, app.code_keys()), (Tab::Code, Keys::Terminal));

    end(&app);
}

/// The terminal's text drafts into the form and never starts a thread.
#[test]
fn a_draft_from_the_terminal_waits_in_the_form() {
    let mut app = coding("start-terminal-draft");

    toggle(&mut app);
    app.compose.prompt.set_text("look: ");
    app.code_step(Step::Draft("2 tests failed".into()));

    assert!(app.form_shown() && app.outcome.is_none());
    assert!(app.compose.prompt.text().contains("2 tests failed"));

    end(&app);
}
