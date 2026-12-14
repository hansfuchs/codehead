use super::*;

fn view() -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new("panetest-0000", Path::new("/tmp"), "thread p", tx)
}

fn press(view: &mut View, code: KeyCode, modifiers: KeyModifiers) -> bool {
    view.key(KeyEvent::new(code, modifiers))
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Row 0: `home` left of the views; a click on it: the start screen (the view ends).
#[test]
fn the_home_pill_goes_to_the_start_screen() {
    let mut view = view();
    let text = screen(&mut view);
    let row0 = text.lines().next().unwrap_or_default();

    assert!(
        row0.contains("home") && row0.find("home") < row0.find(" chat "),
        "{row0}"
    );

    let home = view.layout.home_rect;

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: home.x + 1,
        row: home.y,
        modifiers: KeyModifiers::NONE,
    });

    assert!(view.mouse_exit && matches!(view.exit, Exit::Back));

    // 0 count of waiting threads on the pill
    assert!(row0.contains(" home   chat ") && !row0.contains('│'), "{row0}");
}

/// ctrl+p → threads → the card of this thread → ctrl+o → a → y: archived, the view goes to
/// the start screen's threads tab; the prompt's draft stays.
#[test]
fn archiving_this_thread_from_the_menu_goes_home() {
    let thread = crate::engine::store::Thread::new("archive from view", "task", Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), "archive from view", tx);

    view.prompt.input.set_text("half a message");
    view.open_menu();
    view.menu
        .as_mut()
        .unwrap()
        .list
        .set_cards(vec![crate::ui::thread_card::Card {
            id: thread.id.clone(),
            title: "archive from view".into(),
            state: "open".into(),
            ..Default::default()
        }]);

    // quick → threads (tab bar), ↓ repos, ↓ views, ↓ status, ↓ the list
    for code in [
        KeyCode::Right,
        KeyCode::Down,
        KeyCode::Down,
        KeyCode::Down,
        KeyCode::Down,
    ] {
        press(&mut view, code, KeyModifiers::NONE);
    }

    press(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let text = screen(&mut view);

    assert!(text.contains("archive: worktree + branch go"), "{text}");

    press(&mut view, KeyCode::Char('a'), KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(text.contains("archive 1 thread(s)?"), "{text}");
    assert!(
        press(&mut view, KeyCode::Char('y'), KeyModifiers::NONE),
        "the view ends"
    );
    assert!(matches!(
        view.exit,
        Exit::Home(crate::screens::quick_menu::Home::Threads)
    ));
    assert_eq!(crate::engine::store::load(&thread.id).unwrap().state, "archived");
    assert_eq!(view.prompt.input.text(), "half a message");

    let _ = crate::engine::store::delete(&thread.id);
}

#[test]
fn view_bar_shows_both_views_and_alt_digits_switch() {
    let mut view = view();
    let text = screen(&mut view);

    // the changes label may carry a count (other tests share the thread id)
    assert!(
        text.contains(" chat   changes") && text.contains("files  thread p"),
        "{text}"
    );
    assert!(
        text.contains("ctrl+.: actions · ctrl+f: search") && !text.contains("F1-F4"),
        "{text}"
    );
    assert!(view.pane_keys().contains("F1-F4: views"));

    // the view bar on row 0
    assert!(text.lines().next().unwrap().contains(" chat "), "{text}");

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Changes);

    let text = screen(&mut view);

    assert!(
        text.contains("space: select") && text.contains("v: reviewed") && !text.contains("tab: next"),
        "{text}"
    );

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Chat);
}

/// Ctrl+.: the panel's menu right of the panel with its ship steps; the review's never over
/// the cursor's row; the prompt's above the prompt; esc closes it, tab too and moves the focus on.
#[test]
fn the_context_menu_opens_beside_the_thing_in_focus() {
    let mut view = view();

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
    screen(&mut view);

    // the panel: right of it, its ship steps under "ship" (shift+tab: left of the review)
    press(&mut view, KeyCode::BackTab, KeyModifiers::SHIFT);

    assert!(view.panes.changes.panel_focus());

    press(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let text = screen(&mut view);
    let menu = view.ctx.as_ref().expect("the panel's menu");

    assert!(menu.items.iter().any(|item| item.section.starts_with("ship")), "{text}");
    assert!(text.contains("─ ship ─"), "{text}");

    let crate::ui::context_menu::Place::Beside(panel, _) = view.panes.changes.ctx_place() else {
        panic!("beside the panel")
    };

    assert!(
        panel.width > 0
            && text
                .lines()
                .any(|line| line.chars().nth(usize::from(panel.right())) == Some('┌')),
        "{text}"
    );

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(
        view.ctx.is_none() && view.panes.changes.panel_focus(),
        "esc: the menu only"
    );

    // S: 0 ship menu of its own
    press(&mut view, KeyCode::Char('S'), KeyModifiers::SHIFT);

    assert!(!screen(&mut view).contains("─ ship ─"));

    // the review: above / below its cursor's row (tab from the panel)
    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(!view.panes.changes.panel_focus() && !view.panes.prompt_focus);

    press(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    screen(&mut view);

    assert!(view.ctx.is_some());

    let crate::ui::context_menu::Place::At(row) = view.panes.changes.ctx_place() else {
        panic!("at the cursor's row")
    };

    assert!(!text.is_empty() && row.height == 1);

    // tab: the menu closes, the focus moves on to the prompt
    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(view.ctx.is_none() && view.panes.prompt_focus);

    // the prompt: above the prompt
    press(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let text = screen(&mut view);

    assert!(
        text.contains("search the chat") && text.contains("IDE on the worktree"),
        "{text}"
    );
}

#[test]
fn tab_moves_between_the_view_and_the_prompt_ctrl_p_is_the_menu() {
    let mut view = view();

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);

    // the ring: panel → review → prompt (left to right, then down); shift+tab: back
    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(
        view.panes.prompt_focus && view.menu.is_none(),
        "tab: the prompt, 0 menu"
    );

    press(&mut view, KeyCode::Char('h'), KeyModifiers::NONE);
    press(&mut view, KeyCode::BackTab, KeyModifiers::SHIFT);

    assert!(
        !view.panes.prompt_focus && !view.panes.changes.panel_focus() && view.prompt.input.text() == "h",
        "shift+tab: back to the review, the text stays"
    );

    press(&mut view, KeyCode::BackTab, KeyModifiers::SHIFT);

    assert!(view.panes.changes.panel_focus(), "shift+tab: the panel");

    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    // the chat: tab never opens the menu; ctrl+p does, from every field
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(view.menu.is_none());

    press(&mut view, KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(view.menu.is_some());

    press(&mut view, KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(view.menu.is_some(), "ctrl+p again: the next tab, still open");

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.menu.is_none(), "esc: closed");

    // the changes view with the keys: ctrl+p opens the menu there too
    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(view.menu.is_some());
}

#[test]
fn changes_view_keeps_letters_from_the_prompt_until_tab() {
    let mut view = view();

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('j'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "", "j: a view key");

    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(view.panes.prompt_focus);

    press(&mut view, KeyCode::Char('h'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "h");

    // esc: the keys back to the view, the text stays
    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!view.panes.prompt_focus && view.prompt.input.text() == "h");
    assert!(view.keys.last_esc.is_none(), "0 interrupt / back timer");
}

#[test]
fn changes_view_selects_lines_comments_on_them_and_filters_with_i_and_esc() {
    let mut view = view();

    press(&mut view, KeyCode::Char('2'), KeyModifiers::ALT);
    view.panes.changes.set_files(crate::features::changes::parse(
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,3 +1,3 @@\n x\n-a\n+b\n y\n",
    ));
    let text = screen(&mut view);

    assert!(text.contains("▾ medium") && text.contains("☐ src/a.rs"), "{text}");

    // ↓ ↓ ↓: head → hunk → ` x` → `- a`; space selects 2 lines (the cursor goes down)
    for _ in 0..3 {
        press(&mut view, KeyCode::Down, KeyModifiers::NONE);
    }

    press(&mut view, KeyCode::Char(' '), KeyModifiers::NONE);
    press(&mut view, KeyCode::Char(' '), KeyModifiers::NONE);

    // c: the modal takes the comment on both lines
    press(&mut view, KeyCode::Char('c'), KeyModifiers::NONE);

    assert!(!view.panes.prompt_focus && view.panes.changes.typing());

    let text = screen(&mut view);

    assert!(text.contains("comment on src/a.rs:2 · removed 2"), "{text}");

    press(&mut view, KeyCode::Char('n'), KeyModifiers::NONE);
    press(&mut view, KeyCode::Enter, KeyModifiers::CONTROL);

    assert_eq!(view.panes.changes.comment_count(), 1);

    let text = screen(&mut view);

    assert!(text.contains("2 · removed 2 · you: n"), "{text}");

    // ctrl+f: the filter takes letters, i too; esc leaves it (0 interrupt timer)
    press(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    press(&mut view, KeyCode::Char('i'), KeyModifiers::NONE);

    assert!(!view.panes.prompt_focus && view.prompt.input.text().is_empty());
    assert!(screen(&mut view).contains("› i "));

    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!view.panes.changes.typing() && view.keys.last_esc.is_none());

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("panetest-0000"));
}

/// Who gets the message: in the prompt box's title row, after the title. The row under the box: state only.
#[test]
fn the_recipient_sits_in_the_prompt_boxs_title_row() {
    let mut view = view();

    view.agents.members = vec!["ada".into(), "zed".into()];
    view.prompt.input.set_text("@ada @zed look");
    let text = screen(&mut view);

    assert!(text.contains(" prompt → ada, zed "), "{text}");
    assert_eq!(text.matches('→').count(), 1, "{text}");
}
