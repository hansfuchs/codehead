use super::*;
use ratatui::backend::TestBackend;

fn press(view: &mut View, codes: &[KeyCode]) {
    for &code in codes {
        view.key(KeyEvent::new(code, KeyModifiers::NONE));
    }
}

fn screen(view: &mut View) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(150, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect()
}

#[test]
fn a_gate_never_blocks_the_owners_message() {
    crate::engine::flows::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut thread = store::Thread::new("gate input", "task", Path::new("/tmp"), vec!["ada".into()]);
    let lib = crate::engine::flows::Library::load(None);
    let mut state = crate::engine::flows::run::FlowState::new(lib.flow("new-feature").unwrap(), &lib, 3, 0);

    state.wait = Some(crate::engine::flows::run::Wait::Gate);
    thread.flow = Some(state);
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), "gate input", tx);

    view.agents.members = thread.agents.clone();
    view.sync_flowbars();
    view.sync_flow_ask();

    let sends = |view: &View| {
        view.ops
            .borrow()
            .iter()
            .filter(|recorded| recorded["op"] == "prompt")
            .count()
    };

    let answers = |view: &View| {
        view.ops
            .borrow()
            .iter()
            .filter(|recorded| recorded["op"] == "flow_answer")
            .count()
    };

    // typed text: the prompt's; the picker and the prompt's border say what ctrl+enter does
    let text = screen(&mut view).join("\n");

    assert!(
        text.contains("ctrl+enter: your message (the wait stays)")
            && text.contains("ctrl+enter: message to @ada, the gate stays · shift+tab: answer")
            && !text.contains("reply ·"),
        "{text}"
    );

    assert_a_message_keeps_the_gate(&mut view, sends, answers);
    assert_changes_waits_for_the_owners_words(&mut view, sends, answers);

    let _ = store::delete(&thread.id);
}

fn assert_a_message_keeps_the_gate(view: &mut View, sends: impl Fn(&View) -> usize, answers: impl Fn(&View) -> usize) {
    for character in "1 more".chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }

    assert_eq!(
        view.prompt.input.text(),
        "1 more",
        "digits and letters: the prompt's, 0 pick"
    );
    assert_eq!(answers(view), 0);

    // ctrl+enter: a message to the waiting agent, the gate stays
    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));

    assert_eq!((sends(view), answers(view)), (1, 0));
    assert_eq!(view.ops.borrow().last().unwrap()["to"], json!(["ada"]));
    assert!(
        view.thread
            .asks
            .iter()
            .any(|ask| ask.tool == crate::engine::flows::run::WAIT_TOOL),
        "the gate stays"
    );
}

fn assert_changes_waits_for_the_owners_words(
    view: &mut View,
    sends: impl Fn(&View) -> usize,
    answers: impl Fn(&View) -> usize,
) {
    // changes (2) with an empty prompt: 0 answer yet, the prompt takes the words
    press(view, &[KeyCode::BackTab, KeyCode::Char('2')]);
    let text = screen(view).join("\n");

    assert_eq!(answers(view), 0, "{:?}", view.ops.borrow());
    assert!(!view.ask.focus);
    assert!(
        text.contains("changes · back to plan: type what to change · ctrl+enter: send · esc: cancel"),
        "{text}"
    );

    // esc: 0 armed outcome, ctrl+enter is a message again
    press(view, &[KeyCode::Esc]);
    let text = screen(view).join("\n");

    assert!(text.contains("ctrl+enter: message to @ada, the gate stays"), "{text}");

    view.prompt.input.set_text("also split the plan");
    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));

    assert_eq!((sends(view), answers(view)), (2, 0));

    // armed again, then the words: ctrl+enter answers the gate with them
    press(view, &[KeyCode::BackTab, KeyCode::Char('2')]);
    view.prompt.input.set_text("split it in 2 phases");
    view.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL));
    let op = view.ops.borrow().last().cloned().unwrap();

    assert_eq!(
        (op["op"].as_str(), op["choice"].as_str(), op["note"].as_str()),
        (Some("flow_answer"), Some("changes"), Some("split it in 2 phases"))
    );
    assert_eq!((sends(view), answers(view)), (2, 1));
    assert!(view.thread.asks.is_empty() && view.gate_choice.is_none());
}

#[test]
fn the_flow_row_shows_a_gate_and_its_box_answers_and_switches() {
    crate::engine::flows::fixtures::install();

    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut thread = store::Thread::new("flow view", "task", Path::new("/tmp"), vec!["ada".into()]);
    let lib = crate::engine::flows::Library::load(None);
    let mut state = crate::engine::flows::run::FlowState::new(lib.flow("new-feature").unwrap(), &lib, 3, 0);

    state.wait = Some(crate::engine::flows::run::Wait::Gate);
    thread.flow = Some(state);
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), "flow view", tx);

    view.agents.members = thread.agents.clone();
    view.sync_flowbars();

    // closed: 0 flow row, the card's 4th row has the step; a click on it opens the box (the
    // row of before on its bottom), a 2nd click closes it
    let text = screen(&mut view).join("\n");

    assert!(
        text.contains("⏸ 4/9 plan approval") && !text.contains("◆ new feature · 4/9"),
        "{text}"
    );

    let card = text
        .lines()
        .position(|line| line.contains("⏸ 4/9 plan approval"))
        .unwrap();

    assert!(
        text.lines().nth(card - 3).is_some_and(|line| line.contains("ada")),
        "name 3 rows above the step: {text}"
    );

    let row = view.agents.flow_slots.borrow()[0].1;
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x + 3,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    };

    view.mouse(click);
    let text = screen(&mut view).join("\n");

    assert!(
        text.contains("◆ new feature · 4/9 plan approval · @ada")
            && text.contains("⏸ gate plan approval: answer below"),
        "{text}"
    );

    view.mouse(click);
    let text = screen(&mut view).join("\n");

    assert!(!text.contains("◆ new feature · 4/9"), "{text}");

    // the gate: a question in the picker under the stream; it never takes the keys (the owner
    // may write first), tab gives them to it; the prompt's text goes along as the note
    view.sync_flow_ask();

    assert!(!view.ask.focus, "an empty prompt, 0 keys: the gate still waits for tab");

    assert_flow_gate_completion(&thread, view);
}

fn assert_flow_gate_completion(thread: &store::Thread, mut view: View) {
    view.prompt.input.set_text("split the plan");
    let text = screen(&mut view).join("\n");

    assert!(
        text.contains("waits on you")
            && text.contains("gate after “plan approval”")
            && text.contains("approve · go on")
            && text.contains("changes · back to plan")
            && !text.contains("reply ·"),
        "{text}"
    );

    press(&mut view, &[KeyCode::BackTab]);

    assert!(view.ask.focus);

    press(&mut view, &[KeyCode::Down, KeyCode::Enter]);
    let op = view
        .ops
        .borrow()
        .iter()
        .find(|recorded| recorded["op"] == "flow_answer")
        .cloned()
        .unwrap();

    assert_eq!(
        (op["choice"].as_str(), op["note"].as_str()),
        (Some("changes"), Some("split the plan"))
    );
    assert_eq!(view.prompt.input.text(), "");
    assert!(view.thread.asks.is_empty(), "answered: the flow's ask goes");
    assert!(
        !view.ops.borrow().iter().any(|recorded| recorded["op"] == "answer"),
        "0 host ask answer"
    );

    // change the flow: the box asks now / after at once, then the start step
    view.open_flow("ada", false);
    view.stream.dirty = true;
    let text = screen(&mut view).join("\n");

    println!("{text}");

    assert_flow_gate(thread, view, &text);
}

fn assert_flow_gate(thread: &store::Thread, mut view: View, text: &String) {
    assert!(text.contains("every step runs on @ada") && text.contains("◀"), "{text}");

    press(
        &mut view,
        &[
            KeyCode::Char('c'),
            KeyCode::Char('t'),
            KeyCode::Char('h'),
            KeyCode::Char('o'),
            KeyCode::Enter,
        ],
    );
    let text = screen(&mut view).join("\n");

    println!("{text}");

    assert!(
        text.contains("switch now") && text.contains("after current flow"),
        "{text}"
    );

    press(&mut view, &[KeyCode::Enter, KeyCode::Down, KeyCode::Enter]);
    let op = view
        .ops
        .borrow()
        .iter()
        .find(|recorded| recorded["op"] == "flow_set")
        .cloned()
        .unwrap();

    assert_eq!(
        (op["flow"].as_str(), op["start"].as_u64(), op["mode"].as_str()),
        (Some("thorough"), Some(1), Some("now"))
    );

    let text = screen(&mut view).join("\n");

    assert!(
        text.contains("→ thorough at the next tool boundary") || text.contains("4/9 plan approval → thorough"),
        "{text}"
    );

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
}
