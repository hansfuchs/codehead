use super::section_tests::{buffer, mouse, row_of, run_view, text};
use super::*;

fn press(view: &mut View, code: KeyCode) {
    view.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn cursor_text(view: &mut View) -> String {
    buffer(view);
    let row = view.cursor_row().expect("a cursor row");

    view.stream.drawn.rows[row]
        .line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect()
}

#[test]
fn shift_tab_puts_the_cursor_on_the_newest_section_and_esc_gives_the_prompt_back() {
    let mut view = run_view("sectionkeys-0000");

    view.prompt.input.set_text("a draft");
    buffer(&mut view);
    press(&mut view, KeyCode::BackTab);

    assert_eq!(view.region(), Region::Sections);
    assert!(cursor_text(&mut view).contains("looked"), "the newest section first");
    assert!(
        text(&buffer(&mut view))
            .concat()
            .contains("esc: prompt · ↑↓: move · enter: open"),
        "a narrow pane keeps the first keys"
    );
    assert!(
        view.section_keys().contains("enter: open · ctrl+.: actions"),
        "the menu of the rest comes next"
    );

    press(&mut view, KeyCode::Enter);
    let rows = text(&buffer(&mut view));

    assert!(
        row_of(&rows, "x.rs") > row_of(&rows, "looked"),
        "enter opened the run: {rows:#?}"
    );

    press(&mut view, KeyCode::Down);

    assert!(!cursor_text(&mut view).contains("looked"), "↓ steps into the open run");

    press(&mut view, KeyCode::Up);

    assert!(cursor_text(&mut view).contains("looked"), "↑ back on the head");

    press(&mut view, KeyCode::Esc);

    assert_eq!(view.region(), Region::Prompt);
    assert_eq!(
        view.prompt.input.text(),
        "a draft",
        "the keys never typed into the prompt"
    );
}

#[test]
fn a_right_click_on_a_section_puts_the_cursor_there() {
    let mut view = run_view("sectionkeys-0001");
    let rows = text(&buffer(&mut view));
    let head = row_of(&rows, "looked");

    mouse(&mut view, MouseEventKind::Down(MouseButton::Right), 10, head);

    assert!(cursor_text(&mut view).contains("looked"));
}
