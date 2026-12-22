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

/// alt+m, then LETTER: a row of the code tab's small menu.
pub(super) fn menu(view: &mut View, letter: char) {
    press(view, KeyCode::Char('m'), KeyModifiers::ALT);
    press(view, KeyCode::Char(letter), KeyModifiers::NONE);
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
fn the_menus_c_gives_the_chat_the_keys_and_the_editor_gets_every_other_key() {
    let mut view = view("keys");

    view.start_editor(echo_editor());
    let text = wait_for(&mut view, 200, "ready");

    assert!(view.editor_keys(), "{text}");
    assert!(text.contains(" code "), "{text}");

    // the older quick key is the editor's; alt+1 in it only says where the chat is
    press(&mut view, KeyCode::Char('i'), KeyModifiers::CONTROL);
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);

    assert!(view.editor_keys());
    assert_eq!(
        view.toast.as_ref().unwrap().0,
        "alt+1 is the editor now. alt+m c shows the chat."
    );

    menu(&mut view, 'c');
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
fn the_chat_opens_beside_the_editor_and_stays_until_it_is_hidden() {
    let mut view = view("layout");

    view.prompt.input.set_text("my draft @");
    view.start_editor(echo_editor());

    // the chat's place and size at each width: the new-thread form's
    for (width, chat) in [
        (200, Rect::new(154, 1, 46, 28)),
        (110, Rect::new(72, 1, 38, 28)),
        (90, Rect::new(0, 15, 90, 14)),
    ] {
        let alone = wait_for(&mut view, width, "ready");

        assert_eq!(view.layout.view_rect, Rect::new(0, 1, width, 28), "{alone}");
        assert!(!alone.contains("my draft") && !alone.contains("checks"), "{alone}");
        assert!(alone.contains("ctrl+t: terminal · alt+m: menu"), "{alone}");

        menu(&mut view, 'c');
        let open = screen(&mut view, width);
        let editor = view.layout.view_rect;

        assert!(open.contains("ready") && open.contains("my draft"), "{open}");
        assert!(!open.contains("checks"), "{open}");
        assert_eq!(view.layout.stream_rect.as_position(), chat.as_position());
        assert!(chat.contains(view.layout.input_rect.as_position()) && !editor.intersects(chat));
        assert_eq!(editor.area() + chat.area(), u32::from(width) * 28);

        // the editor has the keys again, the chat still shows; its row goes to it, then hides it
        press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

        assert!(view.editor_keys());
        assert!(screen(&mut view, width).contains("my draft"));

        menu(&mut view, 'c');

        assert_eq!(view.region(), Region::Prompt);

        menu(&mut view, 'c');

        assert!(view.editor_keys());
    }

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// A click in the editor gives it the keys, whatever had them in the chat; the chat stays.
#[test]
fn a_click_in_the_editor_takes_the_keys_from_the_chat() {
    let mut view = view("click");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    menu(&mut view, 'c');
    screen(&mut view, 200);
    press(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    screen(&mut view, 200);

    assert!(view.find.focus);

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 20,
        row: 10,
        modifiers: KeyModifiers::NONE,
    });

    assert!(view.editor_keys() && !view.find.focus);

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn after_the_editor_ends_the_hidden_prompt_gets_0_text() {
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
    view.paste("pasted");

    assert_eq!(view.prompt.input.text(), "");

    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);
    press(&mut view, KeyCode::Char('y'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "y", "tab: the chat");
}

#[test]
fn alt_1_from_another_tab_gives_the_editor_the_keys() {
    let mut view = view("back");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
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
fn the_code_tab_starts_its_editor_with_the_keys_in_it() {
    let mut view = view("auto");

    view.panes.code.resolve = |_, _| Some(echo_editor());
    view.set_pane(Pane::Code);
    let text = wait_for(&mut view, 200, "ready");

    press(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);

    assert!(text.contains("ready"), "{text}");
    assert!(view.editor_keys());
    assert_eq!(view.prompt.input.text(), "");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn an_editor_the_owner_quit_stays_quit() {
    let mut view = view("quit");

    view.panes.code.resolve = |_, _| Some(echo_editor());
    view.set_pane(Pane::Code);
    wait_for(&mut view, 200, "ready");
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

    menu(&mut view, 'c');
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

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn the_editor_keeps_f6_f3_alt_2_and_alt_m_are_codeheads() {
    let mut view = view("escape");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.panes.code.side.menu_open() && !touched(&view));

    // once more: all commands; a 3rd time: closed
    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_some());

    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_none() && !view.panes.code.side.menu_open());

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Changes);
    assert!(!view.panes.prompt_focus && !touched(&view));

    press(&mut view, KeyCode::F(1), KeyModifiers::NONE);

    assert!(view.editor_keys());

    // F3: a view, as from every other view
    press(&mut view, KeyCode::F(3), KeyModifiers::NONE);

    assert_eq!(view.panes.pane, Pane::ALL[2]);
    assert!(!touched(&view));

    press(&mut view, KeyCode::F(1), KeyModifiers::NONE);
    press(&mut view, KeyCode::F(6), KeyModifiers::NONE);

    assert!(view.editor_keys() && touched(&view));

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

#[test]
fn tab_stays_in_the_chat_and_esc_goes_to_the_editor() {
    let mut view = view("walk");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    menu(&mut view, 'c');
    press(&mut view, KeyCode::Char('d'), KeyModifiers::NONE);

    for code in [KeyCode::Tab, KeyCode::BackTab] {
        press(&mut view, code, KeyModifiers::NONE);

        assert!(!view.editor_keys(), "{code:?}");
    }

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.editor_keys());
    assert_eq!(view.prompt.input.text(), "d");
    assert!(!touched(&view));

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// The threads come over the editor, which gets its keys back.
#[test]
fn the_threads_key_puts_the_threads_over_the_editor() {
    let mut view = view("narrow");

    view.agents.members = vec!["zed".into()];
    view.start_editor(echo_editor());
    wait_for(&mut view, 100, "ready");

    for close in [
        (KeyCode::Char('t'), KeyModifiers::ALT),
        (KeyCode::Char('p'), KeyModifiers::CONTROL),
        (KeyCode::Esc, KeyModifiers::NONE),
    ] {
        press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

        let text = screen(&mut view, 100);

        assert!(view.threads_overlay.is_open());
        assert!(text.contains("esc: close") && text.contains("type to search"), "{text}");

        press(&mut view, close.0, close.1);

        assert!(!view.threads_overlay.is_open() && view.editor_keys(), "{close:?}");
    }

    assert!(!touched(&view), "0 key of the box went into the editor");

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}

/// alt+m twice: the whole menu, 1 level above the small one.
#[test]
fn the_whole_menu_is_behind_the_small_one_and_alt_1_in_both_is_the_editor() {
    let mut view = view("quick-row");

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");
    menu(&mut view, 'm');

    let text = screen(&mut view, 200);

    assert!(text.contains("code tab · all commands"), "{text}");
    assert!(text.contains("editor: the code tab, the keys in it"), "{text}");

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(
        view.menu.is_none() && view.panes.code.side.menu_open(),
        "esc: 1 level back"
    );

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.editor_keys() && !view.panes.code.side.menu_open());

    let (one, alt) = (KeyCode::Char('1'), KeyModifiers::ALT);
    let (first, none) = (KeyCode::F(1), KeyModifiers::NONE);

    for (menus, code, modifiers) in [(1, one, alt), (1, first, none), (2, one, alt), (2, first, none)] {
        menu(&mut view, 'c');

        assert_eq!(view.region(), Region::Prompt);

        for _ in 0..menus {
            press(&mut view, KeyCode::Char('m'), alt);
        }

        press(&mut view, code, modifiers);

        assert!(
            view.menu.is_none() && !view.panes.code.side.menu_open(),
            "{menus} {code:?}"
        );
        assert!(view.editor_keys(), "{menus} {code:?}");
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

/// Both esc reach the editor too; a key between them, or a 2nd one later, does not leave.
#[test]
fn a_2nd_esc_in_the_editor_or_its_chat_leaves_the_thread() {
    let mut view = view("leave");
    let escape = KeyEvent::from(KeyCode::Esc);

    view.start_editor(echo_editor());
    wait_for(&mut view, 200, "ready");

    assert!(!view.key(escape));
    assert!(!view.key(KeyEvent::from(KeyCode::Char('o'))));
    assert!(!view.key(escape));
    assert!(view.key(escape), "the 2nd esc in a row");

    view.keys.last_esc = None;
    menu(&mut view, 'c');

    assert!(!view.key(escape));
    assert!(view.editor_keys(), "the 1st esc: to the editor");
    assert!(view.key(escape));
    assert!(matches!(view.exit, Exit::Back));

    press(&mut view, KeyCode::Enter, KeyModifiers::NONE);
}
