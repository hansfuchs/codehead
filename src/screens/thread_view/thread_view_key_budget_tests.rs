//! The key budget of the thread view's tasks: a task with 0 key of its own takes `ctrl+.` and
//! its letter, 2 keys, from the prompt.

use super::*;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();

    View::new(id, Path::new("/tmp"), "t", tx)
}

fn press(view: &mut View, keys: &[KeyEvent]) -> usize {
    for key in keys {
        view.key(*key);
    }

    keys.len()
}

fn ctx_letter(letter: char) -> [KeyEvent; 2] {
    [
        KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL),
        KeyEvent::new(KeyCode::Char(letter), KeyModifiers::NONE),
    ]
}

#[test]
fn every_tool_run_opens_in_2_keys() {
    crate::engine::sequences::fixtures::install();

    let mut view = view(&format!("budget-runs-{}", std::process::id()));
    let keys = press(&mut view, &ctx_letter('o'));

    assert!(view.stream.all_runs && keys <= 2, "ctrl+. o: {keys} keys");
}

#[test]
fn the_tokens_box_opens_in_2_keys() {
    crate::engine::sequences::fixtures::install();

    let mut view = view(&format!("budget-tokens-{}", std::process::id()));

    view.cost_box.snap = Some(crate::features::cost::Snap::default());
    let keys = press(&mut view, &ctx_letter('c'));

    assert!(view.cost_box.expanded && keys <= 2, "ctrl+. c: {keys} keys");
}

#[test]
fn the_quick_modal_takes_1_key_and_esc_closes_it() {
    crate::engine::sequences::fixtures::install();

    let mut view = view(&format!("budget-quick-{}", std::process::id()));

    view.prompt.input.set_text("draft");
    press(&mut view, &[KeyEvent::new(KeyCode::Char('i'), KeyModifiers::CONTROL)]);

    assert!(view.menu.is_some(), "ctrl+i: the quick modal");

    press(&mut view, &[KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)]);

    assert!(view.menu.is_none());
    assert_eq!(view.prompt.input.text(), "draft");
}
