use super::super::code_unsaved::Unsaved;
use super::super::{Field, Outcome, Tab};
use super::{Agent, App, drawn, key, test_app, type_text};
use crate::domain::spaces::Space;
use crate::features::code::{Known, Place};
use crate::infra::fixture::sh;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::path::PathBuf;
use std::sync::mpsc::channel;

fn agent(name: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: "claude".into(),
        ..Agent::default()
    }
}

fn place() -> Place {
    Place {
        file: "src/landed_main.rs".into(),
        first: 85,
        last: 92,
        text: "let unpushed = 1;\n".into(),
    }
}

/// The form open over a tab with 0 editor (its answers: the test's), amon picked.
fn form(name: &str) -> (App, PathBuf) {
    let mut app = test_app();
    let dir = crate::infra::fixture::temp_dir(name);

    app.agent_list.agents = vec![agent("amon"), agent("wally")];
    app.compose.picks = vec!["amon".into()];
    app.code_tab.dir = dir.clone();
    app.code_tab.resolve = |_, _| None;
    app.open_code_tab();
    app.open_code_form();

    (app, dir)
}

fn plain(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

pub(crate) fn press(app: &mut App, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn each_width_shows_the_prompt_the_agents_the_branch_and_the_start() {
    let (mut app, dir) = form("code-form-widths");

    app.code_form.place = Some(place());
    app.compose.prompt.set_text("merge the 2 loops");

    for width in [80, 100, 120, 160] {
        let text = drawn(&mut app, width, 36);

        for part in [
            "New thread",
            "merge the 2 loops",
            "landed_main.rs:85-92",
            "amon",
            "start",
            "alt+2",
        ] {
            assert!(text.contains(part), "{width}: 0 `{part}`\n{text}");
        }
    }

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn alt_2_takes_the_draft_to_the_full_form_and_alt_1_leaves_it_beside_the_editor() {
    let (mut app, dir) = form("code-form-tabs");

    type_text(&mut app, "merge the loops");
    app.code_form.place = Some(place());
    key(&mut app, KeyCode::Char('2'), KeyModifiers::ALT);
    let full = drawn(&mut app, 120, 42);

    assert!(!app.form_shown());
    assert!(
        full.contains("merge the loops") && full.contains("landed_main.rs:85-92"),
        "{full}"
    );

    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(
        app.form_shown() && !app.form_keys(),
        "the form stays, the editor has the keys"
    );
    assert_eq!(app.compose.prompt.text(), "merge the loops");
    assert_eq!(app.code_form.place, Some(place()));

    app.open_code_form();
    plain(&mut app, KeyCode::Esc);

    assert!(app.form_shown() && !app.form_keys(), "esc: the keys only");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_message_has_the_place_until_backspace_in_an_empty_prompt() {
    let (mut app, dir) = form("code-form-place");

    type_text(&mut app, "x");
    app.code_form.place = Some(place());
    let message = app.message();

    assert!(
        message.contains("landed_main.rs:85-92`\n```\nlet unpushed = 1;\n```"),
        "{message}"
    );

    plain(&mut app, KeyCode::Backspace);

    assert!(app.code_form.place.is_some(), "the text goes first");

    plain(&mut app, KeyCode::Backspace);

    assert_eq!(app.code_form.place, None);

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_selection_with_a_fence_gets_a_longer_one() {
    let (mut app, dir) = form("code-form-fence");

    app.code_form.place = Some(Place {
        text: "```sh\nls\n```".into(),
        ..place()
    });

    let text = app.place_message().unwrap();

    assert!(text.ends_with("\n````\n```sh\nls\n```\n````"), "{text}");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_agents_list_opens_left_of_the_form_and_picks() {
    let (mut app, dir) = form("code-form-agents");

    app.agent_list.plans = vec![crate::engine::limits::Window {
        harness: "claude".into(),
        label: "five_hour".into(),
        pct: 38.0,
        ..Default::default()
    }];
    drawn(&mut app, 140, 36);
    plain(&mut app, KeyCode::Tab);
    plain(&mut app, KeyCode::Enter);

    let list = drawn(&mut app, 140, 36);

    let column = |part: &str| {
        list.lines()
            .find_map(|line| Some(line.split_once(part)?.0.chars().count()))
    };

    let form = column("New thread").expect("the form");

    assert!(column("wally").is_some_and(|wally| wally + 5 < form), "{list}");
    assert!(column("38% used").is_some_and(|used| used + 8 < form), "{list}");

    plain(&mut app, KeyCode::Down);
    plain(&mut app, KeyCode::Char(' '));

    assert_eq!(app.compose.picks, ["amon", "wally"]);

    plain(&mut app, KeyCode::Esc);
    let closed = drawn(&mut app, 140, 36);

    assert!(app.form_keys() && !app.code_form.agents, "{closed}");

    let row = app.code_form.regions.agents;

    press(&mut app, row.x + 1, row.y);

    assert!(app.code_form.agents);

    let _ = std::fs::remove_dir_all(dir);
}

/// The editor's answer arrives: 0 unsaved files start at once, else the question waits for a key.
#[test]
fn unsaved_files_hold_the_start_until_enter_or_esc() {
    let (mut app, dir) = form("code-form-unsaved");

    type_text(&mut app, "go");

    let (sender, asked) = channel();

    app.unsaved = Unsaved::Asking(asked);
    sender
        .send(Known {
            place: None,
            unsaved: Some(vec!["src/landed_main.rs".into(), "src/mod.rs".into()]),
        })
        .unwrap();

    assert!(app.poll_unsaved());

    for width in [80, 140] {
        let text = drawn(&mut app, width, 36);

        assert!(
            text.contains("2 files have unsaved edits") && text.contains("landed_main.rs · mod.rs"),
            "{text}"
        );
    }

    plain(&mut app, KeyCode::Char('x'));
    plain(&mut app, KeyCode::Esc);

    assert!(app.form_keys() && app.outcome.is_none() && app.compose.prompt.text() == "go");

    let (saved, saving) = channel();

    app.unsaved = Unsaved::Saving(saving);
    saved.send(Some(Vec::new())).unwrap();
    app.poll_unsaved();

    assert!(matches!(app.outcome, Some(Outcome::New { .. })));

    let _ = std::fs::remove_dir_all(dir);
}

/// An editor that can't tell, or is gone, can have unsaved text: the owner decides.
#[test]
fn zero_answer_of_the_editor_starts_nothing() {
    let (mut app, dir) = form("code-form-no-answer");

    type_text(&mut app, "go");

    for answer in [Some(Known::default()), None] {
        let (sender, asked) = channel();

        app.unsaved = Unsaved::Asking(asked);

        if let Some(known) = answer {
            sender.send(known).unwrap();
        }

        drop(sender);
        app.poll_unsaved();

        assert!(app.unsaved_question() && app.outcome.is_none());
    }

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failed_save_asks_again() {
    let (mut app, dir) = form("code-form-failed-save");
    let (saved, saving) = channel();

    app.unsaved = Unsaved::Saving(saving);
    saved.send(Some(vec!["src/mod.rs".into()])).unwrap();
    app.poll_unsaved();

    assert!(app.unsaved_question() && app.outcome.is_none());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_hand_off_leaves_the_editor_on_screen_and_an_empty_form() {
    let (mut app, dir) = form("code-form-hand-off");

    type_text(&mut app, "go");
    app.code_form.place = Some(place());

    assert!(app.hands_off());

    app.clear_task();
    app.handed_off(&["amon".into()], None);

    assert!(!app.form_shown() && app.tab == Tab::Code && app.code_form.place.is_none());
    assert!(app.compose.prompt.is_empty());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_repo_in_0_space_asks_for_1_in_the_form() {
    let (mut app, dir) = form("code-form-space");
    let space = |id: &str| Space {
        id: id.into(),
        name: id.into(),
        ..Space::default()
    };

    sh(&dir, "git init -q");
    app.leave_code_form();
    app.open_code_form();
    app.task_space.dir.clone_from(&dir);
    app.task_space.set_spaces(vec![space("personal"), space("work")]);
    app.compose.prompt.set_text("merge the 2 loops");

    let wide = drawn(&mut app, 160, 36);
    let sheet = drawn(&mut app, 80, 24);
    let low = drawn(&mut app, 160, 24);

    for text in [wide, sheet, low] {
        for part in [
            "merge the 2 loops",
            "personal",
            "+ new space",
            "amon",
            "everything else",
        ] {
            assert!(text.contains(part), "0 `{part}`\n{text}");
        }
    }

    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    let waits = app.outcome.is_none() && app.compose.field == Field::Space;

    plain(&mut app, KeyCode::Right);
    let picked = app.task_space.picked.clone();

    // `+ new space`: its form over the editor and the form
    plain(&mut app, KeyCode::Right);
    plain(&mut app, KeyCode::Enter);
    let over = drawn(&mut app, 160, 36);

    plain(&mut app, KeyCode::Esc);
    let back = drawn(&mut app, 160, 36);

    assert!(waits);
    assert_eq!(picked.as_deref(), Some("work"));
    assert!(!over.contains("New thread"), "{over}");
    assert!(back.contains("New thread"), "{back}");

    let _ = std::fs::remove_dir_all(dir);
}
