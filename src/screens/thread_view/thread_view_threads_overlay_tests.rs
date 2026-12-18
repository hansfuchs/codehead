//! The threads in an 80×24 window: the box over the thread, the next-thread key.

use super::sidebar_tests::{screen, view};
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

/// VIEW with `half a` in its prompt, title 5 blocked, title 7 to review.
fn waiting(id: &str) -> View {
    let mut view = view(id);
    let list = view.sidebar.list.as_mut().unwrap();

    list.cards[5].agents.blocked = true;
    list.cards[7].completion.review = true;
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
    let mut view = waiting("overlay-keys");

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
    let shown = rows(&mut view);

    let at = |needle: &str| {
        shown
            .iter()
            .position(|row| row.contains(needle))
            .unwrap_or_else(|| panic!("0 {needle}: {shown:#?}"))
    };

    assert!(at("threads") < at("type to filter") && at("type to filter") < at("needs you · 2"));
    assert!(at("needs you") < at("title 5") && at("title 5") < at("title 7") && at("title 7") < at("rest · 7"));
    assert!(shown[at("esc: close")].contains("enter: open · alt+n: next that waits"));

    press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);

    assert!(!view.threads_overlay.is_open());
    assert_eq!(view.prompt.input.text(), "half a", "the prompt as it was");
}

#[test]
fn typing_filters_and_enter_opens_the_thread() {
    let mut view = waiting("overlay-type");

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
    let mut view = waiting("overlay-mouse");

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
    let row = rows(&mut view).iter().position(|row| row.contains("title 7")).unwrap();

    click(&mut view, 10, row as u16);

    assert_eq!(opens(&view), Some("other-0007"));
    assert_eq!(view.prompt.input.text(), "half a");
}

/// 80×24, a half-typed prompt: 1 key goes to the thread that asks, in the box too.
#[test]
fn alt_n_goes_to_the_next_thread_that_waits() {
    for boxed in [false, true] {
        let mut view = waiting("overlay-next");

        if boxed {
            press(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
        }

        assert!(press(&mut view, KeyCode::Char('n'), KeyModifiers::ALT), "{boxed}");
        assert_eq!(opens(&view), Some("other-0005"));
        assert_eq!(view.prompt.input.text(), "half a");
    }
}

#[test]
fn alt_n_with_0_waiting_threads_says_so() {
    let mut view = view("overlay-none");

    rows(&mut view);

    assert!(!press(&mut view, KeyCode::Char('n'), KeyModifiers::ALT));
    assert!(
        view.toast
            .as_ref()
            .is_some_and(|(toast, _)| toast.contains("0 threads wait"))
    );
}
