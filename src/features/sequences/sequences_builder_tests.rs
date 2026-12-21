use super::*;
use crate::engine::sequences::Kind;

fn press(tab: &mut SequencesTab, code: KeyCode) {
    tab.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn typed(tab: &mut SequencesTab, text: &str) {
    for character in text.chars() {
        press(tab, KeyCode::Char(character));
    }
}

fn screen(tab: &mut SequencesTab, width: u16) -> (ratatui::Terminal<ratatui::backend::TestBackend>, String) {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, 40)).unwrap();

    terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    let buffer = terminal.backend().buffer().clone();
    let rows: Vec<String> = (0..buffer.area.height)
        .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect();

    (terminal, rows.join("\n"))
}

#[test]
fn the_picker_adds_a_check_a_gate_and_an_action_that_run_as_they_are() {
    crate::engine::sequences::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
    let mut tab = SequencesTab::new(None);

    press(&mut tab, KeyCode::Char('n'));
    typed(&mut tab, "ship it");
    press(&mut tab, KeyCode::Enter);
    let (_, picker) = screen(&mut tab, 140);

    assert!(
        picker.contains("$ check") && picker.contains("◇ if / else") && picker.contains("↑ action"),
        "0 query: the kinds on top\n{picker}"
    );

    typed(&mut tab, "plan");
    press(&mut tab, KeyCode::Enter);

    // enter on the 1st row: a check; ↓↓: a gate; a typed `act`: the action
    press(&mut tab, KeyCode::Char('a'));
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Char('a'));
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Char('a'));
    typed(&mut tab, "act");
    press(&mut tab, KeyCode::Enter);
    let lib = Library::load(None);
    let nodes = sequences::resolve(lib.sequence("ship-it").unwrap(), &lib);

    let kinds: Vec<_> = nodes.iter().map(|node| node.kind).collect();

    assert_eq!(kinds, [Kind::Agent, Kind::Check, Kind::Gate, Kind::Action]);
    assert!(nodes.iter().all(|node| node.errors.is_empty()), "{nodes:?}");
    assert_eq!(sequences::lint(&nodes), Vec::<(usize, String)>::new());

    let (_, canvas) = screen(&mut tab, 140);

    assert!(
        canvas.contains("$ check") && canvas.contains("skips if checks ✓") && canvas.contains("↑ action"),
        "{canvas}"
    );

    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
}

#[test]
fn enter_on_a_gate_card_edits_its_question_and_a_click_picks_a_card() {
    crate::engine::sequences::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
    let mut tab = SequencesTab::new(None);

    press(&mut tab, KeyCode::Char('n'));
    typed(&mut tab, "gated");
    press(&mut tab, KeyCode::Enter);
    typed(&mut tab, "plan");
    press(&mut tab, KeyCode::Enter);
    press(&mut tab, KeyCode::Char('a'));
    typed(&mut tab, "gate");
    press(&mut tab, KeyCode::Enter);

    // a click on the 1st step's card, then ↓ and enter: the gate's fields
    screen(&mut tab, 140);
    let card = tab.hit_regions.rail_rows.iter().find(|(_, i)| *i == 0).unwrap().0;

    tab.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: card.x + 2,
        row: card.y + 1,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(tab.node, 0);

    press(&mut tab, KeyCode::Down);
    press(&mut tab, KeyCode::Enter);
    let labels: Vec<_> = tab
        .editor
        .as_ref()
        .unwrap()
        .fields
        .iter()
        .map(|field| field.0)
        .collect();

    assert_eq!(labels, ["label", "ask", "skip when"]);

    for _ in 0.."look before it goes on?".len() {
        press(&mut tab, KeyCode::Backspace);
    }

    typed(&mut tab, "ship?");
    tab.key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL));
    let lib = Library::load(None);

    assert_eq!(
        lib.sequence("gated").unwrap().steps[1].kinds.ask.as_deref(),
        Some("ship?")
    );

    let _ = std::fs::remove_dir_all(sequences::user_dir("flows").parent().unwrap());
}
