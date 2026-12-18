use crate::domain::landed::Land;
use crate::engine::store::{self, MarkState};
use crate::features::thread_list::{Act, Mode, StatusTab, ThreadList};
use crate::ui::thread_card::Card;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A thread in the store and its card with LAND.
fn stored(title: &str, land: Land) -> Card {
    let thread = store::Thread::new(title, "task", &std::env::temp_dir(), vec!["ada".into()]);

    thread.save().unwrap();

    Card {
        id: thread.id,
        title: title.into(),
        state: "open".into(),
        land: Some(land),
        ..Default::default()
    }
}

fn list_of(mode: Mode, cards: Vec<Card>) -> ThreadList {
    let mut list = ThreadList::new(mode, None, None, cards);

    list.stat_pick = Some(StatusTab::All);
    list
}

fn press(list: &mut ThreadList, code: KeyCode, modifiers: KeyModifiers) {
    list.key(KeyEvent::new(code, modifiers));
}

/// LETTER's action out of the actions menu.
fn act(list: &mut ThreadList, letter: char) {
    press(list, KeyCode::Char('.'), KeyModifiers::CONTROL);
    press(list, KeyCode::Char(letter), KeyModifiers::NONE);
}

fn text(list: &mut ThreadList) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(90, 24)).unwrap();

    terminal.draw(|frame| list.draw(frame, frame.area(), 0)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    buffer.content().iter().map(ratatui::buffer::Cell::symbol).collect()
}

fn mark_in_store(id: &str) -> Option<MarkState> {
    store::load(id).unwrap().owner_choices.mark.map(|mark| mark.state)
}

/// The start screen: a thread git calls shipped → `o`: open, by the owner; `x`: git's word again.
#[test]
fn a_falsely_shipped_thread_goes_open_and_back() {
    let card = stored("landed by a foreign commit", Land::Landed);
    let id = card.id.clone();
    let mut list = list_of(Mode::Manage, vec![card]);

    assert_eq!(ThreadList::section(&list.cards[0]), 2);
    assert_eq!(
        list.acts(),
        [
            Act::Open,
            Act::Archive,
            Act::MarkOpen,
            Act::Edit,
            Act::Context,
            Act::Delete
        ]
    );

    act(&mut list, 's');

    assert_eq!(mark_in_store(&id), None, "shipped already: 0 mark");

    press(&mut list, KeyCode::Esc, KeyModifiers::NONE);

    act(&mut list, 'o');
    let marked = text(&mut list);

    assert_eq!(mark_in_store(&id), Some(MarkState::Open));
    assert_eq!(ThreadList::section(&list.cards[0]), 0);
    assert!(
        marked.contains("◇ open · marked") && marked.contains("marked open"),
        "{marked}"
    );
    assert!(marked.contains("open 1") && marked.contains("shipped 0"), "{marked}");
    assert!(list.acts().contains(&Act::Unmark) && list.acts().contains(&Act::MarkShipped));

    act(&mut list, 'x');

    assert_eq!(mark_in_store(&id), None);
    assert_eq!(ThreadList::section(&list.cards[0]), 2);
    assert!(!list.acts().contains(&Act::Unmark));

    let _ = store::delete(&id);
}

/// The menu: letters filter, the marks are in the ctrl+. dropdown. Open work the owner gave up:
/// shipped by hand, until an agent works on it again.
#[test]
fn the_menu_marks_open_work_shipped_from_the_dropdown() {
    let card = stored("left as it is", Land::Dirty(2));
    let id = card.id.clone();
    let mut list = list_of(Mode::Switch, vec![card]);

    press(&mut list, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let dropdown = text(&mut list);

    assert!(
        dropdown.contains("mark shipped") && !dropdown.contains("mark open") && !dropdown.contains("unmark"),
        "{dropdown}"
    );

    press(&mut list, KeyCode::Char('s'), KeyModifiers::NONE);
    let marked = text(&mut list);

    assert_eq!(mark_in_store(&id), Some(MarkState::Shipped));
    assert_eq!(list.query(), "", "the letter ran the action");
    assert_eq!(ThreadList::section(&list.cards[0]), 2);
    assert!(marked.contains("⇲ shipped · marked"), "{marked}");

    list.cards[0].agents.busy = true;

    assert_eq!(ThreadList::section(&list.cards[0]), 0, "an agent at work: open");
    assert!(!list.acts().contains(&Act::MarkShipped));

    let _ = store::delete(&id);
}

/// The selection: the mark goes on each thread it changes, never on an archived one.
#[test]
fn a_selection_takes_the_mark_on_each_open_thread() {
    let mut cards = vec![
        stored("one", Land::Main),
        stored("two", Land::Unmerged),
        stored("gone", Land::Unmerged),
    ];

    cards[2].state = "archived".into();
    let ids: Vec<String> = cards.iter().map(|card| card.id.clone()).collect();
    let mut list = list_of(Mode::Manage, cards);

    list.sel = ids.iter().cloned().collect();
    act(&mut list, 's');
    let marked = text(&mut list);

    assert_eq!(mark_in_store(&ids[0]), Some(MarkState::Shipped));
    assert_eq!(mark_in_store(&ids[1]), Some(MarkState::Shipped));
    assert_eq!(mark_in_store(&ids[2]), None, "archived: 0 mark");
    assert!(marked.contains("2 threads marked shipped"), "{marked}");

    for id in &ids {
        let _ = store::delete(id);
    }
}

/// The sidebar and the menu: space on an empty filter picks, ctrl+. runs an action on the picks;
/// a query keeps its spaces.
#[test]
fn the_switcher_picks_several_threads_with_space() {
    let cards = vec![
        stored("first one", Land::Unmerged),
        stored("second one", Land::Unmerged),
    ];
    let ids: Vec<String> = cards.iter().map(|card| card.id.clone()).collect();
    let mut list = list_of(Mode::Switch, cards);

    press(&mut list, KeyCode::Char(' '), KeyModifiers::NONE);
    press(&mut list, KeyCode::Char(' '), KeyModifiers::NONE);
    act(&mut list, 's');

    assert_eq!(mark_in_store(&ids[0]), Some(MarkState::Shipped));
    assert_eq!(mark_in_store(&ids[1]), Some(MarkState::Shipped));
    assert!(list.sel.is_empty(), "the action clears the picks");

    for code in [KeyCode::Char('o'), KeyCode::Char(' '), KeyCode::Char('o')] {
        press(&mut list, code, KeyModifiers::NONE);
    }

    assert_eq!(list.query(), "o o", "a query types its space");
    assert!(list.sel.is_empty());

    for id in &ids {
        let _ = store::delete(id);
    }
}
