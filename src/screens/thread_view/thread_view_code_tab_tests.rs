use std::time::Instant;

use super::*;

/// A view on its own dir (the editors are 1 per dir, process wide), in a WIDTH x 30 terminal.
pub(super) fn view(name: &str) -> View {
    crate::features::code::keep_all();

    let (tx, _rx) = crate::infra::bus::channel();
    let dir = crate::infra::fixture::temp_dir(&format!("code-tab-{name}"));

    View::new(&format!("codetab-{name}"), &dir, "thread c", tx)
}

/// A program that says `ready`, reads 1 line, shows it, and ends.
pub(super) fn echo_editor() -> crate::features::code::Editor {
    crate::features::code::Editor {
        name: "echo".into(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "stty -echo; printf ready; read line; printf \" got:$line\"; sleep 0.2".into(),
        ],
        open: crate::features::code::Open::Restart,
        socket: None,
    }
}

pub(super) fn press(view: &mut View, code: KeyCode, modifiers: KeyModifiers) {
    view.key(KeyEvent::new(code, modifiers));
}

pub(super) fn screen(view: &mut View, width: u16) -> String {
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(width, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// The screen once it holds WANT (10 s at most: a loaded test machine).
pub(super) fn wait_for(view: &mut View, width: u16, want: &str) -> String {
    let started = Instant::now();

    loop {
        let text = screen(view, width);
        if text.contains(want) || started.elapsed() > Duration::from_secs(10) {
            return text;
        }

        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn alt_1_swaps_the_keys_and_the_editor_gets_every_other_key() {
    let mut view = view("keys");

    view.start_editor(echo_editor());
    let text = wait_for(&mut view, 200, "ready");

    assert!(view.editor_keys(), "{text}");
    assert!(text.contains(" code "), "{text}");

    // the older quick key is the editor's; alt+1: the keys to the prompt
    press(&mut view, KeyCode::Char('i'), KeyModifiers::CONTROL);
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);

    assert!(view.menu.is_none());
    assert!(!view.editor_keys());
    assert_eq!(view.prompt.input.text(), "x");

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('h'), KeyModifiers::NONE);
    press(&mut view, KeyCode::Char('i'), KeyModifiers::NONE);
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
    let text = wait_for(&mut view, 200, "got:");

    assert!(view.editor_keys());
    assert_eq!(view.prompt.input.text(), "x");
    assert!(text.contains("got:hi"), "{text}");
}

#[test]
fn wide_the_editor_is_left_of_the_chat_narrow_over_the_prompt() {
    let mut view = view("layout");

    view.start_editor(echo_editor());
    let text = wait_for(&mut view, 200, "ready");
    let editor = view.layout.view_rect;

    assert!(view.layout.wide_split, "{text}");
    assert!(
        editor.width > 0 && editor.right() < view.layout.input_rect.x,
        "{editor:?}"
    );

    let text = wait_for(&mut view, 100, "ready");

    assert!(!view.layout.wide_split);
    assert_eq!(view.layout.view_rect.width, 100, "{text}");

    // narrow, the prompt's keys: the editor stays (the chat is its own tab)
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    let text = screen(&mut view, 100);

    assert!(!view.editor_keys());
    assert_eq!(view.layout.view_rect.width, 100);
    assert!(text.contains("ready"), "{text}");

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn an_editor_that_ends_gives_the_keys_to_the_prompt() {
    let mut view = view("ends");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);

    let started = Instant::now();

    while crate::features::code::live(&view.panes.code.dir) && started.elapsed() < Duration::from_secs(5) {
        view.poll_code();
        std::thread::sleep(Duration::from_millis(20));
    }

    let text = screen(&mut view, 100);

    assert!(!view.editor_keys());
    assert!(text.contains("0 editor runs · alt+1 / F1: start it"), "{text}");

    press(&mut view, KeyCode::Char('y'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "y");
}

#[test]
fn alt_1_from_another_tab_gives_the_editor_the_keys() {
    let mut view = view("back");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);

    assert_eq!(view.panes.pane, Pane::Code);
    assert!(view.editor_keys());
    assert_eq!(view.prompt.input.text(), "");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn a_file_the_editor_cant_take_is_named_and_the_clipboard_stays() {
    let mut view = view("open");
    let editor = crate::features::code::Editor {
        open: crate::features::code::Open::Manual,
        ..echo_editor()
    };

    view.start_editor(editor);
    wait_for(&mut view, 200, "ready");
    let file = view.panes.code.dir.join("src/main.rs");

    crate::infra::clip::LAST.set("mine".into());
    let opened = view.open_in_editor(&file, 3);

    assert!(opened);
    assert!(view.editor_keys());
    assert_eq!(crate::infra::clip::LAST.with_borrow(Clone::clone), "mine");
    assert!(
        view.toast
            .as_ref()
            .is_some_and(|(toast, _)| toast.contains("open src/main.rs:3 in it"))
    );

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn a_file_with_0_editor_goes_to_the_ide() {
    let mut view = view("none");

    let opened = view.open_in_code_tab(Some((Path::new("src/main.rs"), 1)));

    assert!(!opened);
    assert!(!view.code_shown());
}

#[test]
fn the_code_tab_starts_its_editor_and_the_prompt_keeps_the_keys() {
    let mut view = view("auto");

    view.panes.code.resolve = |_, _| Some(echo_editor());
    view.set_pane(Pane::Code);
    let text = wait_for(&mut view, 200, "ready");

    press(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);

    assert!(text.contains("ready"), "{text}");
    assert!(!view.editor_keys());
    assert_eq!(view.prompt.input.text(), "x");

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn an_editor_the_owner_quit_stays_quit() {
    let mut view = view("quit");

    view.panes.code.resolve = |_, _| Some(echo_editor());
    view.set_pane(Pane::Code);
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);

    let started = Instant::now();

    while crate::features::code::live(&view.panes.code.dir) && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }

    view.poll_code();
    screen(&mut view, 200);

    assert!(!view.code_shown());
}

#[test]
fn open_in_ide_jumps_to_the_code_tab_at_the_line() {
    let mut view = view("jump");

    view.panes.code.resolve = |_, target| {
        let at = target.map_or_else(String::new, |(file, line)| format!("{}:{line}", file.display()));

        Some(crate::features::code::Editor {
            argv: vec!["sh".into(), "-c".into(), format!("printf 'at {at}'; read line")],
            ..echo_editor()
        })
    };

    view.set_pane(Pane::Changes);

    view.open_at("src/main.rs", 7);
    let text = wait_for(&mut view, 200, "main.rs:7");

    assert_eq!(view.panes.pane, Pane::Code);
    assert!(view.editor_keys());
    assert!(text.contains("src/main.rs:7"), "{text}");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn a_paste_goes_where_the_keys_are() {
    let mut view = view("paste");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");

    let to_editor = view.paste_editor("hi\n");
    let text = wait_for(&mut view, 200, "got:hi");

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    let to_prompt = view.paste_editor("x");

    assert!(to_editor);
    assert!(text.contains("ready got:hi"), "{text}");
    assert!(!to_prompt);
}

fn touched(view: &View) -> bool {
    crate::features::code::with(&view.panes.code.dir, |session| session.touched).unwrap_or(true)
}

#[test]
fn a_menu_over_the_editor_takes_the_keys() {
    let mut view = view("overlay");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    view.open_menu();
    press(&mut view, KeyCode::Down, KeyModifiers::NONE);
    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.menu.is_none());
    assert!(!touched(&view));
    assert!(view.editor_keys());
}

#[test]
fn an_untouched_editor_restarts_in_its_place() {
    let mut view = view("restart");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    view.restart_editor(crate::features::code::Editor {
        argv: ["sh", "-c", "printf again; sleep 5"].map(String::from).to_vec(),
        ..echo_editor()
    });
    let text = wait_for(&mut view, 200, "again");

    assert!(text.contains("again"), "{text}");
    assert!(!text.contains("ready"), "{text}");
}

#[test]
fn the_auto_start_opens_the_first_changed_file_at_its_line() {
    let mut view = view("first-change");
    let dir = view.panes.code.dir.clone();

    crate::infra::fixture::sh(
        &dir,
        "git init -q && printf 'a\\nb\\n' > lib.rs && git add . && git commit -qm init && printf 'a\\nb\\nc\\n' > lib.rs",
    );

    view.panes.code.resolve = |_, target| {
        let at = target.map_or_else(String::new, |(file, line)| format!("{}:{line}", file.display()));

        Some(crate::features::code::Editor {
            argv: vec!["sh".into(), "-c".into(), format!("printf 'at {at}'; read line")],
            ..echo_editor()
        })
    };

    view.set_pane(Pane::Code);
    let text = wait_for(&mut view, 200, "lib.rs:3");

    assert!(text.contains("lib.rs:3"), "{text}");

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// The sidebar's keys (alt+t, ctrl+p) in the editor: 1 press hides the sidebar, the next shows it
/// with the keys in its threads; the editor gets neither.
#[test]
fn the_sidebar_key_hides_and_shows_it_from_the_editor() {
    let mut view = view("hide-and-show");

    view.prompt.input.set_text("draft");
    view.agents.members = vec!["zed".into()];
    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");

    for (letter, modifiers) in [('t', KeyModifiers::ALT), ('p', KeyModifiers::CONTROL)] {
        assert!(view.sidebar.shown() && view.editor_keys());

        press(&mut view, KeyCode::Char(letter), modifiers);
        let hidden = screen(&mut view, 200);

        assert!(!view.sidebar.shown() && !hidden.contains("tokens"), "{hidden}");
        assert!(view.editor_keys(), "the keys stay in the editor");

        press(&mut view, KeyCode::Char(letter), modifiers);
        let shown = screen(&mut view, 200);

        assert_eq!(view.region(), Region::Threads);
        assert!(
            shown.contains(" THREADS ") && shown.contains("esc: editor · alt+t: hide"),
            "{shown}"
        );

        press(&mut view, KeyCode::Esc, KeyModifiers::NONE);
        screen(&mut view, 200);
    }

    assert!(view.sidebar.shown() && view.editor_keys() && !touched(&view));
    assert_eq!(view.prompt.input.text(), "draft");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn the_editor_keeps_f3_alt_3_and_alt_m_are_codeheads() {
    let mut view = view("escape");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_some() && !touched(&view));

    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Changes);
    assert!(!view.panes.prompt_focus && !touched(&view));

    press(&mut view, KeyCode::F(1), KeyModifiers::NONE);

    assert!(view.editor_keys());

    press(&mut view, KeyCode::F(3), KeyModifiers::NONE);

    assert!(view.editor_keys() && touched(&view));

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn esc_and_tab_in_the_prompt_never_enter_the_editor() {
    let mut view = view("walk");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('d'), KeyModifiers::NONE);

    for code in [KeyCode::Esc, KeyCode::Tab, KeyCode::BackTab] {
        press(&mut view, code, KeyModifiers::NONE);

        assert!(!view.editor_keys(), "{code:?}");
    }

    view.set_region(Region::Prompt);
    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);
    let back = view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(back, "esc esc: codehead's start screen");
    assert_eq!(view.prompt.input.text(), "d");
    assert!(!touched(&view));
}

#[test]
fn the_sidebar_key_without_room_says_why_and_moves_nothing() {
    let mut view = view("narrow");

    view.agents.members = vec!["zed".into()];
    view.start_editor(echo_editor());
    wait_for(&mut view, 100, "ready");
    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(view.editor_keys());
    assert!(
        view.toast
            .as_ref()
            .is_some_and(|(toast, _)| toast.contains("this window: 100"))
    );

    let text = screen(&mut view, 100);
    let footer = text.lines().last().unwrap_or_default();

    assert!(
        [" EDITOR ", "alt+1 / F1: prompt", "the threads need 130 columns"]
            .iter()
            .all(|part| footer.contains(part)),
        "{footer}"
    );

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// The window shrinks while the threads have the keys: back to the editor, never the prompt.
#[test]
fn a_shrunk_window_gives_the_threads_keys_back_to_the_editor() {
    let mut view = view("shrink");

    view.agents.members = vec!["zed".into()];
    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    view.set_region(Region::Threads);

    let shrunk = screen(&mut view, 100);

    assert!(view.editor_keys() && !touched(&view), "{shrunk}");
    assert!(
        view.toast
            .as_ref()
            .is_some_and(|(toast, _)| toast.contains("this window: 100"))
    );

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// The quick modal over the editor offers the way out of it, not the way in.
#[test]
fn the_quick_modal_over_the_editor_offers_the_prompt() {
    let mut view = view("quick-row");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    for _ in 0..6 {
        press(&mut view, KeyCode::Down, KeyModifiers::NONE);
    }

    let menu = screen(&mut view, 200);

    assert!(menu.contains("prompt: the keys out of the editor"), "{menu}");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);

    assert!(view.menu.is_none());
    assert_eq!(view.region(), Region::Prompt, "{menu}");

    // the row's own key, in the open menu: back to the editor, and out again
    for (code, modifiers, in_editor) in [
        (KeyCode::Char('1'), KeyModifiers::ALT, true),
        (KeyCode::F(1), KeyModifiers::NONE, false),
    ] {
        press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

        assert!(view.menu.is_some());

        press(&mut view, code, modifiers);

        assert!(view.menu.is_none() && view.editor_keys() == in_editor, "{code:?}");
    }

    assert!(!touched(&view));
}

/// An editor that runs already (the thread opens again) never takes the keys.
#[test]
fn a_thread_opens_on_the_chat_also_wide_with_a_live_editor() {
    let mut first = view("opens");

    first.start_editor(echo_editor());
    wait_for(&mut first, 200, "ready");

    let mut again = view("opens");

    again.checkout_state.checkouts = vec![again.panes.code.dir.clone()];
    screen(&mut again, 200);
    press(&mut again, KeyCode::Char('x'), KeyModifiers::NONE);

    assert_eq!(again.panes.pane, Pane::Chat);
    assert_eq!(again.prompt.input.text(), "x");

    press(&mut again, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(again.editor_keys());

    press(&mut again, KeyCode::Enter, KeyModifiers::NONE);
}
