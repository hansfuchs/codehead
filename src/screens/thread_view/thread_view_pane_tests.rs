use super::*;

fn view() -> View {
    view_of("panetest-0000")
}

/// A test that saves something uses its own ID: the others run in parallel on `view`'s.
fn view_of(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new(id, Path::new("/tmp"), "thread p", tx)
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

/// Row 0: the views first, 0 `home` (esc esc: the start screen).
#[test]
fn the_bar_starts_with_the_views() {
    let mut view = view();
    let text = screen(&mut view);
    let row0 = text.lines().next().unwrap_or_default();

    assert!(row0.trim_start().starts_with("code "), "{row0}");
    assert!(!row0.contains("home"), "{row0}");
}

/// The sidebar's threads → the card of this thread → ctrl+. → a → y: archived, the view goes
/// to the start screen's threads sidebar; the prompt's draft stays.
#[test]
fn archiving_this_thread_from_the_sidebar_goes_home() {
    let thread = crate::engine::store::Thread::new("archive from view", "task", Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), "archive from view", tx);

    view.prompt.input.set_text("half a message");
    let card = crate::ui::thread_card::Card {
        id: thread.id.clone(),
        title: "archive from view".into(),
        state: "open".into(),
        ..Default::default()
    };
    let mut list = crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some(thread.id.clone()),
        None,
        vec![card],
    );

    // the list has the keys, its cursor on the card (0 draw: the sidebar needs agents to fit)
    list.focus = crate::features::thread_list::Focus::List;
    view.sidebar.list = Some(list);
    view.sidebar.keys = true;
    press(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    press(&mut view, KeyCode::Char('a'), KeyModifiers::NONE);

    assert!(
        press(&mut view, KeyCode::Char('y'), KeyModifiers::NONE),
        "the view ends"
    );
    assert!(matches!(view.exit, Exit::Back));
    assert_eq!(crate::engine::store::load(&thread.id).unwrap().state, "archived");
    assert_eq!(view.prompt.input.text(), "half a message");

    let _ = crate::engine::store::delete(&thread.id);
}

#[test]
fn view_bar_shows_both_views_and_alt_digits_switch() {
    let mut view = view();
    let text = screen(&mut view);

    assert!(
        text.contains(" code   chat   changes") && text.contains("files  thread p"),
        "{text}"
    );
    assert!(
        text.contains("ctrl+.: actions · ctrl+f: search") && !text.contains("F1-F5"),
        "{text}"
    );
    assert!(view.pane_keys().contains("F1-F5: views"));

    // the view bar on row 0
    assert!(text.lines().next().unwrap().contains(" code "), "{text}");

    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Changes);

    let text = screen(&mut view);

    assert!(
        text.contains("space: select") && text.contains("v: reviewed") && !text.contains("tab: next"),
        "{text}"
    );

    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);

    assert_eq!(view.panes.pane, Pane::Code);
}

/// Ctrl+.: the panel's menu right of the panel with its ship steps; the review's never over
/// the cursor's row; the prompt's above the prompt; esc closes it, tab too and moves the focus on.
#[test]
fn the_context_menu_opens_beside_the_thing_in_focus() {
    let mut view = view();

    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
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
fn tab_moves_between_the_view_and_the_prompt_ctrl_i_is_quick() {
    let mut view = view();

    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);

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

    // the chat: tab never opens the quick modal; alt+m does, from every field
    press(&mut view, KeyCode::Char('1'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Tab, KeyModifiers::NONE);

    assert!(view.menu.is_none());

    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_some());

    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_none(), "alt+m again: closed");

    // the changes view with the keys: alt+m opens the quick modal there too
    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
    press(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);

    assert!(view.menu.is_some());
}

#[test]
fn changes_view_keeps_letters_from_the_prompt_until_tab() {
    let mut view = view();

    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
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
    let id = "panetest-comment";
    let mut view = view_of(id);

    press(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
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

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(id));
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

/// The live URL shows only with room for it; without it the title keeps its columns.
#[test]
fn a_link_without_room_takes_0_columns_of_the_title() {
    let mut view = view();

    view.urls_state.urls = vec![format!("https://{}.localhost", "x".repeat(90))];
    let text = screen(&mut view);
    let row0 = text.lines().next().unwrap_or_default();

    assert!(row0.contains("thread p") && !row0.contains('↗'), "{row0}");
}
