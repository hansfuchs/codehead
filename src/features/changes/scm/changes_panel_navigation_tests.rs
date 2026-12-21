use super::*;

#[test]
fn the_panel_lists_sections_levels_and_letters() {
    let mut view = test_view();

    view.changes.untracked.insert("tests/a_test.rs".into());
    view.changes.staged.insert("src/a.rs".into(), false);
    let text = draw(&mut view, 120, 30);
    let all = text.join("\n");

    assert!(
        all.contains("▾ STAGED  1")
            && all.contains("▾ CHANGES  4")
            && all.contains("▾ COMMENTS  0")
            && all.contains("▾ STASH  0"),
        "{all}"
    );
    assert!(all.contains("▾ medium") && all.contains("▾ low"), "{all}");

    let staged = text.iter().position(|line| line.contains("STAGED")).unwrap();

    assert!(
        text[staged + 1].contains("a.rs") && text[staged + 1].contains('M'),
        "{all}"
    );

    let panel = |line: &String| line.chars().take(30).collect::<String>();

    assert!(
        text.iter()
            .any(|line| panel(line).contains("a_test.rs") && panel(line).trim_end().ends_with('U')),
        "untracked: U: {all}"
    );

    // tab: the keys to the panel; left on a label folds it
    alt_tap(&mut view);

    assert!(view.scm.focus);

    view.scm.at = view
        .scm
        .rows
        .iter()
        .position(|row| *row == PRow::Section(Sec::Changes, 4))
        .unwrap();
    view.key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    let all = draw(&mut view, 120, 30).join("\n");

    assert!(all.contains("▸ CHANGES") && !all.contains("▾ medium"), "{all}");
}

#[test]
fn the_panel_takes_the_keys_and_letters_with_a_modifier_do_nothing() {
    let mut view = test_view();

    draw(&mut view, 120, 30);

    assert!(view.scm.shown && !view.scm.focus);

    // alt+P, ctrl+s: 0 push, 0 stage (only the plain letters act)
    assert_eq!(
        view.key(KeyEvent::new(
            KeyCode::Char('P'),
            KeyModifiers::ALT | KeyModifiers::SHIFT
        )),
        Act::None
    );
    assert_eq!(
        view.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        Act::None
    );
    assert!(view.operation_state.op.is_none());

    // ctrl+b: 0 effect (tab gives the panel the keys)
    view.key(KeyEvent::new(KeyCode::Char('b'), KeyModifiers::CONTROL));

    assert!(view.scm.shown && !view.scm.focus);

    view.focus_panel(true);

    assert!(view.scm.shown && view.scm.focus);
}

#[test]
fn the_panel_shows_on_a_narrow_screen() {
    let mut view = test_view();

    let all = draw(&mut view, 70, 30).join("\n");

    assert!(all.contains("STAGED"), "{all}");
}

#[test]
fn space_picks_files_and_right_jumps_to_one() {
    let mut view = test_view();

    draw(&mut view, 120, 30);
    alt_tap(&mut view);
    let first = view
        .scm
        .rows
        .iter()
        .position(|row| matches!(row, PRow::File(_, false)))
        .unwrap();

    view.scm.at = first;
    view.key(KeyEvent::new(KeyCode::Char(' '), KeyModifiers::NONE));

    assert_eq!(view.scm.picked.len(), 1);
    assert_eq!(view.scm.at, first + 1);

    view.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));

    let PRow::File(i, _) = view.scm.rows[first + 1] else {
        panic!()
    };

    assert!(view.layout.rows[view.at].head && view.layout.rows[view.at].file == i);
}

#[test]
fn space_on_a_section_picks_every_item_in_it_again_unpicks() {
    let mut view = test_view();

    draw(&mut view, 120, 30);
    view.scm.focus = true;
    view.sync_rows();
    let unstaged = view
        .changes
        .files
        .iter()
        .filter(|file| view.changes.staged.get(&file.path) != Some(&true))
        .count();

    assert!(unstaged > 0);

    view.scm.at = view
        .scm
        .rows
        .iter()
        .position(|row| matches!(row, PRow::Section(Sec::Changes, _)))
        .unwrap();

    assert!(matches!(press(&mut view, KeyCode::Char(' ')), Act::Toast(toast) if toast == format!("{unstaged} picked")));
    assert_eq!(view.scm.picked.len(), unstaged);
    assert!(
        matches!(view.scm.rows[view.scm.at], PRow::Section(Sec::Changes, _)),
        "the cursor stays"
    );

    // folded: space still takes the hidden files
    press(&mut view, KeyCode::Char(' '));

    assert!(view.scm.picked.is_empty());

    press(&mut view, KeyCode::Left);
    press(&mut view, KeyCode::Char(' '));

    assert_eq!(view.scm.picked.len(), unstaged);
}

#[test]
fn arrows_and_page_keys_move_between_the_list_and_the_commit_message() {
    let mut view = test_view();

    draw(&mut view, 120, 30);
    view.scm.focus = true;
    view.sync_rows();
    let last = view.scm.rows.len() - 1;

    assert!(last > 0);

    // page down / up: the list's bottom / top
    press(&mut view, KeyCode::PageDown);

    assert_eq!(view.scm.at, last);

    press(&mut view, KeyCode::PageUp);

    assert_eq!(view.scm.at, 0);

    // ↑ on the 1st row: the message box; typing goes there
    press(&mut view, KeyCode::Up);

    assert!(view.scm.msg_focus);

    press(&mut view, KeyCode::Char('k'));

    assert_eq!(view.scm.msg.text(), "k");

    // ↓ on its last row: the list's 1st row
    press(&mut view, KeyCode::Down);

    assert!(!view.scm.msg_focus);
    assert_eq!(view.scm.at, 0);

    // page up on the 1st row: the message box; page down there: the list's bottom
    press(&mut view, KeyCode::PageUp);

    assert!(view.scm.msg_focus);

    press(&mut view, KeyCode::PageDown);

    assert!(!view.scm.msg_focus);
    assert_eq!(view.scm.at, last);
}

#[test]
fn a_click_on_a_panel_file_puts_the_cursor_on_its_head() {
    let mut view = test_view();

    draw(&mut view, 120, 30);
    let (y, i) = view
        .scm
        .lines
        .iter()
        .find_map(|&(y, i, _)| matches!(view.scm.rows.get(i), Some(PRow::File(_, false))).then_some((y, i)))
        .unwrap();

    let PRow::File(file, _) = view.scm.rows[i] else {
        panic!()
    };

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: view.scm.rect.x + 4,
        row: y,
        modifiers: KeyModifiers::NONE,
    });

    assert!(!view.scm.focus && view.scm.at == i);
    assert!(view.layout.rows[view.at].head && view.layout.rows[view.at].file == file);
}

/// `ctrl+.` on the panel: every ship step has its letter, shown right of its state; `p` `p` is
/// the push (outward: a 2nd press), also on a file row (the file's stash: `z`).
#[test]
fn the_panel_menu_runs_the_push_on_p() {
    let mut view = test_view();

    view.changes.ahead = 2;
    let (_, items) = view.panel_ctx_items();
    let push = items.iter().position(|item| item.label == "push").expect("push row");

    assert_eq!(items[push].hint, "p");
    assert!(
        !items.iter().any(|item| item.hint == "p" && item.label != "push"),
        "p: only the push"
    );

    let mut menu = crate::ui::context_menu::Menu::new("panel", items).expect("items");
    let letter = KeyEvent::new(KeyCode::Char('p'), KeyModifiers::NONE);

    // outward: the 1st p arms the row (enter again), the 2nd runs it
    assert_eq!(menu.key(letter), crate::ui::context_menu::Out::None);

    let out = menu.key(letter);

    assert!(
        matches!(
            out,
            crate::ui::context_menu::Out::Run(crate::ui::context_menu::Act::Step(_))
        ),
        "{out:?}"
    );
}

/// The view drawn on TERMINAL: the panel's cursor row bg at Y.
fn drawn_bg(view: &mut View, terminal: &mut ratatui::Terminal<ratatui::backend::TestBackend>, y: u16) -> Color {
    terminal.draw(|frame| view.draw(frame, frame.area())).unwrap();

    terminal.backend().buffer()[(view.scm.rect.x + 4, y)].bg
}

fn wheel(view: &mut View, kind: MouseEventKind) {
    view.mouse(MouseEvent {
        kind,
        column: view.scm.rect.x + 4,
        row: view.scm.rect.y + 2,
        modifiers: KeyModifiers::NONE,
    });
}

#[test]
fn a_clicked_file_keeps_its_row_highlight_while_the_review_has_the_keys() {
    let mut view = test_view();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();

    drawn_bg(&mut view, &mut terminal, 0);
    let (y, _) = view
        .scm
        .lines
        .iter()
        .find_map(|&(y, i, _)| matches!(view.scm.rows.get(i), Some(PRow::File(_, false))).then_some((y, i)))
        .unwrap();

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: view.scm.rect.x + 4,
        row: y,
        modifiers: KeyModifiers::NONE,
    });
    let clicked = drawn_bg(&mut view, &mut terminal, y);
    let below = drawn_bg(&mut view, &mut terminal, y + 1);

    assert!(!view.scm.focus);
    assert_eq!(clicked, theme::pal().surface2);
    assert_ne!(below, theme::pal().surface2);
}

/// The wheel scrolls the list to its end and back, the cursor on its row all the way; a key
/// brings the cursor row back into view.
#[test]
fn the_wheel_scrolls_the_panel_and_leaves_the_cursor_on_its_row() {
    let mut view = test_view();
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 14)).unwrap();

    drawn_bg(&mut view, &mut terminal, 0);
    view.scm.at = 1;
    drawn_bg(&mut view, &mut terminal, 0);
    let count = view.scm.rows.len();
    let mut tops = Vec::new();

    for _ in 0..8 {
        wheel(&mut view, MouseEventKind::ScrollDown);
        drawn_bg(&mut view, &mut terminal, 0);
        tops.push(view.scm.top);
    }

    let bottom = view.scm.top;
    let last_shown = view.scm.lines.iter().map(|&(_, i, _)| i).max().unwrap();

    for _ in 0..8 {
        wheel(&mut view, MouseEventKind::ScrollUp);
        drawn_bg(&mut view, &mut terminal, 0);
    }

    let top = view.scm.top;

    for _ in 0..8 {
        wheel(&mut view, MouseEventKind::ScrollDown);
    }

    drawn_bg(&mut view, &mut terminal, 0);
    view.focus_panel(true);
    view.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    drawn_bg(&mut view, &mut terminal, 0);

    assert!(bottom > 0 && tops.windows(2).all(|pair| pair[0] <= pair[1]), "{tops:?}");
    assert_eq!(last_shown, count - 1, "the wheel reaches the last row");
    assert_eq!(top, 0);
    assert_eq!(view.scm.at, 2, "the cursor stayed on its row, then 1 down");
    assert!(
        view.scm.lines.iter().any(|&(_, i, _)| i == 2),
        "the key scrolled back to the cursor"
    );
}

#[test]
fn y_on_a_panel_file_opens_yazi_on_it() {
    let mut view = test_view();

    draw(&mut view, 120, 30);
    alt_tap(&mut view);
    let first = view
        .scm
        .rows
        .iter()
        .position(|row| matches!(row, PRow::File(_, false)))
        .unwrap();

    let PRow::File(i, _) = view.scm.rows[first] else {
        panic!()
    };

    let gone = std::path::Path::new("/tmp").join(&view.changes.files[i].path);

    view.scm.at = first;

    let act = view.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::NONE));

    assert_eq!(
        act,
        Act::Yazi(gone.parent().unwrap().to_path_buf()),
        "a file not on disk: its folder"
    );
}
