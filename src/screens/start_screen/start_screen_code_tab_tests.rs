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

/// The start: the code tab starts its editor and hands it every key but alt+1-4, F1-F4 and codehead's 2 chords.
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

    // alt+1 has the editor already: a line on the form's new key. From the form: back to the editor
    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);
    let told = drawn(&mut app, 120, 30);

    assert!(app.editor_keys() && told.contains("alt+m c"), "{told}");

    app.open_code_form();
    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.editor_keys() && app.form_shown());

    // F3: the merge tab, as from every other tab
    key(&mut app, KeyCode::F(3), KeyModifiers::NONE);

    assert_eq!(app.tab, Tab::Merge);

    let _ = std::fs::remove_dir_all(dir);
}

/// alt+t opens the threads over the editor and closes them again, the keys back where they were.
#[test]
fn the_threads_key_opens_and_closes_them_over_the_editor() {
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

    assert!(app.threads_popup_open() && there.contains("┌ threads"), "{there}");

    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(app.editor_keys() && !app.threads_popup_open());

    // from the form: back to the form
    app.open_code_form();
    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(app.threads_popup_open());

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.form_keys() && !app.editor_keys());

    // from the threads: alt+1 is the editor
    key(&mut app, KeyCode::Char('t'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(app.editor_keys());

    // the older key
    key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(app.threads_popup_open() && !app.editor_keys());

    let _ = std::fs::remove_dir_all(dir);
}

/// After the editor ran, the new-thread form takes the clicks, not the hidden editor; also before its 1st draw.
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
            [" EDITOR ", "ctrl+t: terminal", "the threads"]
                .iter()
                .all(|part| footer.contains(part)),
            "{width}: {footer}"
        );
    }

    let _ = std::fs::remove_dir_all(dir);
}

/// The small menu over the editor shows, focuses and hides the form; alt+m again is the whole menu.
#[test]
fn the_small_menu_over_the_editor_has_the_form() {
    let mut app = test_app();
    let dir = crate::infra::fixture::temp_dir("start-quick");

    app.code_tab.dir = dir.clone();
    crate::features::code::keep_all();
    app.code_tab.resolve = |_, _| Some(line_editor());
    app.open_code_tab();
    wait_for(&mut app, "code-ready");
    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    let menu = drawn(&mut app, 120, 40);

    assert!(menu.contains("show the new-thread form"), "{menu}");

    key(&mut app, KeyCode::Char('c'), KeyModifiers::NONE);

    assert!(app.form_keys() && !app.editor_keys());

    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    let whole = drawn(&mut app, 120, 40);

    assert!(whole.contains("all commands"), "{whole}");
    assert!(!whole.contains("start it"), "{whole}");

    key(&mut app, KeyCode::F(1), KeyModifiers::NONE);

    assert!(app.overlays.menu.is_none() && app.editor_keys(), "and back");

    app.open_code_form();
    key(&mut app, KeyCode::Char('m'), KeyModifiers::ALT);
    key(&mut app, KeyCode::Char('c'), KeyModifiers::ALT);

    assert!(!app.form_shown() && app.editor_keys(), "from the form it hides it");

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

    app.compose.simple = false;
    app.code_tab.resolve = |_, _| Some(line_editor());

    assert!(app.starts_on_code());

    app.compose.simple = true;

    assert!(!app.starts_on_code());

    app.compose.simple = false;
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
