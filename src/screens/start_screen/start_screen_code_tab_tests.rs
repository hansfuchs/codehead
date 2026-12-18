use super::*;
use std::time::{Duration, Instant};

/// A program that says `code-ready`, reads 1 line and shows it back.
fn line_editor() -> crate::features::code::Editor {
    crate::features::code::Editor {
        name: "line".into(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "stty -echo; printf code-ready; read line; printf \" typed:$line\"; sleep 0.2".into(),
        ],
        open: crate::features::code::Open::Restart,
        socket: None,
    }
}

/// The screen once it holds WANT (10 s at most: a loaded test machine).
fn wait_for(app: &mut App, want: &str) -> String {
    let started = Instant::now();

    loop {
        let text = drawn(app, 120, 30);
        if text.contains(want) || started.elapsed() > Duration::from_secs(10) {
            return text;
        }

        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The start: the code tab starts its editor and hands it every key but alt+1-4, F1 and codehead's 2 chords.
#[test]
fn the_code_tab_starts_its_editor_and_hands_it_the_keys() {
    let mut app = test_app();
    let dir = std::env::temp_dir().join(format!("codehead-start-code-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    let ready = wait_for(&mut app, "code-ready");

    assert!(ready.contains("code-ready") && app.editor_keys(), "{ready}");

    type_text(&mut app, "hi");
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let typed = wait_for(&mut app, "typed:hi");

    assert!(typed.contains("typed:hi"), "{typed}");
    assert_eq!(app.tab, Tab::Code);

    // alt+1: the keys to the tabs row, alt+1 again: back to the editor
    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.tabs_focus && !app.editor_keys());

    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.editor_keys());

    key(&mut app, KeyCode::Char('3'), KeyModifiers::ALT);

    assert_eq!(app.tab, Tab::Merge);

    let _ = std::fs::remove_dir_all(dir);
}

/// alt+t shows the threads with the keys and hides them again, the keys back where they were; F3
/// is the editor's.
#[test]
fn the_sidebar_key_shows_and_hides_it_f3_stays_in_the_editor() {
    let mut app = test_app();
    let dir = std::env::temp_dir().join(format!("codehead-start-escape-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    let ready = wait_for(&mut app, "code-ready");

    assert!(
        ready.contains(" EDITOR ") && ready.contains("alt+t: threads"),
        "{ready}"
    );

    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);
    let there = drawn(&mut app, 120, 30);

    assert!(app.sidebar_keys() && there.contains(" THREADS "), "{there}");

    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);
    drawn(&mut app, 120, 30);

    assert!(app.editor_keys() && !app.thread_list.sidebar.shown());

    // from the tabs row: back to the tabs row
    key(&mut app, KeyCode::F(1), KeyModifiers::NONE);
    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(app.sidebar_keys() && !app.tabs_focus);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.tabs_focus && !app.editor_keys());

    // from the threads: alt+1 is the editor
    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.editor_keys());

    key(&mut app, KeyCode::F(3), KeyModifiers::NONE);

    assert!(app.editor_keys() && app.tab == Tab::Code);

    // the threads on screen, the keys in the editor: the older key hides them in 1 press
    drawn(&mut app, 120, 30);

    assert!(app.thread_list.sidebar.shown());

    key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    drawn(&mut app, 120, 30);

    assert!(app.editor_keys() && !app.thread_list.sidebar.shown());

    let _ = std::fs::remove_dir_all(dir);
}

/// The editor ran, then the new-thread form: its inputs and buttons take the clicks, not the
/// hidden editor; also before the form's 1st draw.
#[test]
fn a_hidden_editor_takes_0_clicks_of_the_form() {
    let mut app = test_app();
    let dir = std::env::temp_dir().join(format!("codehead-start-hidden-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    wait_for(&mut app, "code-ready");
    app.switch_tab(Tab::New);

    assert!(!app.code_mouse(left_press(60, 10)), "before the form's draw");

    app.compose.prompt.set_text("retain this task");
    drawn(&mut app, 120, 42);
    let prompt = app.compose.prompt.area();

    app.mouse(left_press(prompt.x + 6, prompt.y));

    assert_eq!(app.compose.prompt.cursor(), (0, 6));

    let files = app.preview.regions.files_button;

    app.mouse(left_press(files.x, files.y));

    assert!(app.compose.attachments.is_some());

    let _ = std::fs::remove_dir_all(dir);
}

fn left_press(column: u16, row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

/// A toast in a narrow window: the badge and the way out of the editor stay in the footer.
#[test]
fn a_toast_leaves_the_way_out_of_the_editor() {
    let mut app = test_app();
    let dir = crate::infra::fixture::temp_dir("start-toast");

    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    wait_for(&mut app, "code-ready");

    for width in [60, 80] {
        drawn(&mut app, width, 30);
        app.toast("the threads are read again, 1 of them failed", true);
        let text = drawn(&mut app, width, 30);
        let footer = text.trim_end().lines().last().unwrap_or_default();

        assert!(app.editor_keys(), "{width}");
        assert!(
            [" EDITOR ", "alt+1 / F1: tabs row", "the threads"]
                .iter()
                .all(|part| footer.contains(part)),
            "{width}: {footer}"
        );
    }

    let _ = std::fs::remove_dir_all(dir);
}

/// The quick modal over the editor: its row brings the keys to the tabs row, 0 row starts one.
#[test]
fn the_quick_modal_over_the_editor_offers_the_tabs_row() {
    let mut app = test_app();
    let dir = crate::infra::fixture::temp_dir("start-quick");

    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    wait_for(&mut app, "code-ready");
    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    let menu = drawn(&mut app, 120, 40);

    assert!(menu.contains("tabs row: the keys out of the editor"), "{menu}");
    assert!(!menu.contains("start it"), "{menu}");

    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.overlays.menu.is_none() && app.tabs_focus && !app.editor_keys());

    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    key(&mut app, KeyCode::F(1), KeyModifiers::NONE);

    assert!(app.editor_keys(), "and back");

    let _ = std::fs::remove_dir_all(dir);
}

/// 0 editor: the tab says how to start one; the header has the 4 main tabs.
#[test]
fn the_code_tab_without_an_editor_says_how_to_start_one() {
    let mut app = test_app();

    app.open_code_tab();
    let text = drawn(&mut app, 120, 30);

    assert!(text.contains("enter: start"), "{text}");
    assert!(
        ["code", "new", "merge", "settings"]
            .iter()
            .all(|tab| text.contains(tab)),
        "{text}"
    );
}

/// The agents are a section of the settings' rail: ↓ onto it shows the agent cards.
#[test]
fn the_settings_rail_holds_the_agents() {
    let mut app = test_app();

    key(&mut app, KeyCode::Char('4'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);

    for _ in 0..8 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    assert!(app.tab == Tab::Agents && app.cur_tab() == Tab::Settings);
}

/// A plain start opens the code tab only with an editor and a thread; the last tab is the end.
#[test]
fn a_first_run_or_a_machine_without_an_editor_never_starts_on_code() {
    let mut app = test_app();

    app.compose.first_run = false;
    app.code_tab.resolve = |_, _| Some(line_editor());

    assert!(app.starts_on_code());

    app.compose.first_run = true;

    assert!(!app.starts_on_code());

    app.compose.first_run = false;
    app.code_tab.resolve = |_, _| None;

    assert!(!app.starts_on_code());
    assert!(Tab::Settings.next() == Tab::Settings, "0 wrap into the editor");
}

/// 0 notifications: their key says so, 0 empty panel.
#[test]
fn the_notifications_key_with_0_notes_is_a_toast() {
    let mut app = test_app();

    key(&mut app, KeyCode::Char('n'), KeyModifiers::CONTROL);

    assert!(app.overlays.notes_panel.is_none());
    assert!(
        app.overlays
            .toast
            .as_ref()
            .is_some_and(|(toast, _, _)| toast == crate::features::notifications::NONE_UNSEEN)
    );
}

/// A repo with a Helix config of its own: the tab asks, enter is the yes.
#[test]
fn a_repos_helix_config_waits_for_enter_on_its_question() {
    use std::os::unix::fs::PermissionsExt;

    let mut app = test_app();
    let dir = crate::infra::fixture::temp_dir("start-helix-config");
    let bin = dir.join("hx");

    std::fs::create_dir_all(dir.join(".helix")).unwrap();
    std::fs::write(dir.join(".helix/config.toml"), "[keys.normal]").unwrap();
    std::fs::write(&bin, format!("#!/bin/sh\n{}\n", line_editor().argv[2])).unwrap();
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    app.code_tab.dir = dir;

    app.code_tab.resolve = |dir, _| {
        Some(crate::features::code::Editor {
            name: "Helix".into(),
            argv: vec![dir.join("hx").display().to_string()],
            ..line_editor()
        })
    };

    app.open_code_tab();
    let asked = wait_for(&mut app, "new or changed");

    assert!(asked.contains("enter: allow + start Helix"), "{asked}");
    assert!(!app.editor_keys());

    key(&mut app, KeyCode::Char('x'), KeyModifiers::NONE);

    assert!(
        drawn(&mut app, 120, 30).contains("new or changed"),
        "only enter is a yes"
    );

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let ready = wait_for(&mut app, "code-ready");

    assert!(ready.contains("code-ready") && app.editor_keys(), "{ready}");
}
