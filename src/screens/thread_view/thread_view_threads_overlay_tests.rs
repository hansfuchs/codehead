//! The threads popup: the box over the thread.

use super::layout_tests::{screen, view};
use super::*;

const SIZE: (u16, u16) = (80, 24);

fn press(view: &mut View, code: KeyCode, modifiers: KeyModifiers) -> bool {
    view.key(KeyEvent::new(code, modifiers))
}

fn type_text(view: &mut View, text: &str) {
    for character in text.chars() {
        press(view, KeyCode::Char(character), KeyModifiers::NONE);
    }
}

fn rows(view: &mut View) -> Vec<String> {
    screen(view, SIZE.0, SIZE.1)
}

/// VIEW with `half a` in its prompt.
fn half_typed(id: &str) -> View {
    let mut view = view(id);

    rows(&mut view);
    type_text(&mut view, "half a");

    view
}

fn opens(view: &View) -> Option<&str> {
    match &view.exit {
        super::Exit::Open { id, .. } => Some(id),
        _ => None,
    }
}

#[test]
fn alt_t_puts_the_list_over_the_thread_and_takes_it_off_again() {
    let mut view = half_typed("overlay-keys");

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    let shown = rows(&mut view);

    let at = |needle: &str| {
        shown
            .iter()
            .position(|row| row.contains(needle))
            .unwrap_or_else(|| panic!("0 {needle}: {shown:#?}"))
    };

    assert!(at("threads") < at("type to filter") && at("type to filter") < at("title 0"));
    assert!(shown[at("esc: close")].contains("enter: open · ↑: filters"));

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(!view.threads_overlay.is_open());
    assert_eq!(view.prompt.input.text(), "half a", "the prompt as it was");
}

/// The quick key switches: the box goes, the quick modal opens at once.
#[test]
fn the_quick_key_switches_from_the_box_to_the_quick_modal() {
    for (code, modifiers) in [('m', KeyModifiers::ALT), ('i', KeyModifiers::CONTROL)] {
        let mut view = half_typed("overlay-quick");

        press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
        press(&mut view, KeyCode::Char(code), modifiers);

        assert!(view.menu.is_some() && !view.threads_overlay.is_open());
    }
}

#[test]
fn typing_filters_and_enter_opens_the_thread() {
    let mut view = half_typed("overlay-type");

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    type_text(&mut view, "title 8");
    let shown = rows(&mut view).join("\n");

    assert!(shown.contains("title 8") && !shown.contains("title 5"), "{shown}");
    assert!(press(&mut view, KeyCode::Enter, KeyModifiers::NONE), "the view ends");
    assert_eq!(opens(&view), Some("other-0008"));
    assert_eq!(view.prompt.input.text(), "half a");
}

#[test]
fn esc_and_a_click_beside_the_box_close_it_a_click_on_a_row_opens_it() {
    let mut view = half_typed("overlay-mouse");

    let click = |view: &mut View, column: u16, row: u16| {
        view.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    };

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    rows(&mut view);
    press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!view.threads_overlay.is_open());

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    rows(&mut view);
    click(&mut view, 0, 12);

    assert!(!view.threads_overlay.is_open());
    assert_eq!(opens(&view), None);

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    let row = rows(&mut view).iter().position(|row| row.contains("title 2")).unwrap();

    click(&mut view, 10, row as u16);

    assert_eq!(opens(&view), Some("other-0002"));
    assert_eq!(view.prompt.input.text(), "half a");
}

/// A wide window, a tab that is not the chat: the same box, the tab stays.
#[test]
fn the_box_opens_on_every_tab_of_a_wide_window() {
    for pane in Pane::ALL {
        let mut view = half_typed("overlay-wide");

        view.set_pane(pane);
        press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
        let shown = screen(&mut view, 200, 50).join("\n");

        assert!(
            shown.contains("type to filter") && shown.contains("title 2"),
            "{pane:?}: {shown}"
        );

        press(&mut view, KeyCode::Esc, KeyModifiers::NONE);

        assert!(view.panes.pane == pane && !view.threads_overlay.is_open());
    }
}

#[test]
fn a_thread_with_0_agents_has_the_box_too() {
    let mut view = half_typed("overlay-empty");

    view.agents.members.clear();
    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(rows(&mut view).join("\n").contains("title 2"));
}

/// The keys in the agents box: the threads take them, 0 menu of an agent over the box.
#[test]
fn the_box_takes_the_keys_of_the_agents_box() {
    let mut view = half_typed("overlay-agents");

    view.focus_agents(None);
    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(view.threads_overlay.is_open() && view.agents.agents_focus.is_none());
}

#[test]
fn pasted_text_goes_to_the_filter_of_the_open_box() {
    let mut view = half_typed("overlay-paste");

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    view.paste("title 8");

    assert_eq!(view.threads_overlay.open_list().unwrap().query(), "title 8");
    assert_eq!(view.prompt.input.text(), "half a");
}

#[test]
fn a_right_click_on_a_thread_opens_its_actions_a_click_off_them_closes_them() {
    let mut view = half_typed("overlay-actions");

    let press_button = |view: &mut View, button: MouseButton, column: u16, row: u16| {
        view.mouse(MouseEvent {
            kind: MouseEventKind::Down(button),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
    };

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    let row = rows(&mut view).iter().position(|row| row.contains("title 2")).unwrap();

    press_button(&mut view, MouseButton::Right, 10, row as u16);
    let shown = rows(&mut view).join("\n");

    assert!(
        view.threads_overlay.open_list().unwrap().modal() && shown.contains("actions"),
        "{shown}"
    );
    assert!(view.ctx.is_none(), "0 menu of the view");

    press_button(&mut view, MouseButton::Left, 0, 0);

    assert!(view.threads_overlay.is_open(), "the box stays");
    assert!(!view.threads_overlay.open_list().unwrap().modal());
}

/// VIEW's popup with threads of 2 repos: title 1 on a branch, title 2 in a folder with 0 branch.
fn two_repos(id: &str) -> View {
    let mut view = half_typed(id);

    for (i, card) in view.threads_overlay.list.as_mut().unwrap().cards.iter_mut().enumerate() {
        card.repo = Some(format!("/home/me/repo{}", i / 5).into());
        card.dir = Some("/home/me/folder".into());
        card.activity = crate::engine::now_ms() - 5 * 60_000;
    }

    let cards = &mut view.threads_overlay.list.as_mut().unwrap().cards;

    cards[1].branch = "task/one".into();
    cards[1].unread = true;
    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    view
}

#[test]
fn the_box_has_the_repo_show_and_status_filters() {
    let mut view = two_repos("overlay-filters");
    let shown = rows(&mut view).join("\n");

    for row in ["repo  ", "show  ", "status  "] {
        assert!(shown.contains(row), "{row}: {shown}");
    }

    assert!(shown.contains("title 1") && !shown.contains("title 5"), "{shown}");

    press(&mut view, KeyCode::Right, KeyModifiers::NONE);
    let shown = rows(&mut view).join("\n");

    assert!(shown.contains("title 5") && !shown.contains("title 1"), "{shown}");

    let row = shown.lines().position(|row| row.contains("archived")).unwrap();
    let column = shown.lines().nth(row).unwrap().split("archived").next().unwrap();

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: column.chars().count() as u16,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    });

    assert!(rows(&mut view).join("\n").contains("0 archived threads"));
}

#[test]
fn a_card_is_title_and_age_then_branch_then_state() {
    let mut view = two_repos("overlay-cards");
    let shown = rows(&mut view);
    let line = |row: usize| shown[row].trim_matches([' ', '│']);
    let one = shown.iter().position(|row| row.contains("title 1")).unwrap();

    assert!(
        line(one).starts_with("title 1") && line(one).ends_with("● 5m"),
        "{shown:#?}"
    );
    assert_eq!(line(one + 1), "task/one");
    assert!(
        line(one + 2).contains("ended") && line(one + 3).is_empty(),
        "{shown:#?}"
    );

    let here = shown.iter().position(|row| row.contains("title 0")).unwrap();

    assert_eq!(line(here + 1), "folder", "0 branch: the folder");
}
