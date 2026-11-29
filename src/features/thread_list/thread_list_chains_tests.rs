use crate::features::thread_list::{Mode, ThreadList};
use crate::ui::thread_card::Card;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn card(id: &str, chain: &str, relation: Option<&str>, activity: u64) -> Card {
    let mut card = Card {
        id: id.into(),
        title: format!("{id} title"),
        state: "open".into(),
        activity,
        ..Default::default()
    };

    card.lineage.chain = chain.into();
    card.lineage.relation = relation.map(String::from);
    card
}

fn list() -> ThreadList {
    // newest first, as `thread_card::load` sorts them
    let cards = vec![
        card("c3", "c1", Some("handoff"), 50),
        card("solo", "", None, 40),
        card("c2", "c1", Some("branch"), 30),
        card("c1", "", None, 10),
    ];

    ThreadList::new(Mode::Manage, None, None, cards)
}

fn screen(list: &mut ThreadList) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 30)).unwrap();

    terminal.draw(|frame| list.draw(frame, frame.area(), 0)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    (0..30)
        .map(|y| (0..60).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

fn ids(list: &ThreadList) -> Vec<String> {
    list.visible().into_iter().map(|i| list.cards[i].id.clone()).collect()
}

#[test]
fn a_chain_is_1_card_with_its_newest_thread_and_a_count() {
    let mut list = list();

    let drawn = screen(&mut list);

    assert_eq!(ids(&list), ["c3", "solo"]);
    assert!(drawn.contains("3 threads →"), "{drawn}");
    assert!(!drawn.contains("c1 title"), "{drawn}");
}

#[test]
fn right_unfolds_the_chain_with_a_gutter_and_left_folds_it() {
    let mut list = list();

    list.key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE));
    let drawn = screen(&mut list);

    assert_eq!(ids(&list), ["c3", "c2", "c1", "solo"]);
    assert!(drawn.contains("3 threads ←"), "{drawn}");
    assert!(drawn.contains("┣╍") && drawn.contains("branch"), "{drawn}");
    assert!(drawn.contains("┗━") && drawn.contains(" start "), "{drawn}");

    list.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    list.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    list.key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));

    assert_eq!(
        (ids(&list), list.cursor),
        (vec!["c3".to_string(), "solo".to_string()], 0)
    );
}

#[test]
fn the_chain_filter_picks_a_chain_by_any_of_its_ids() {
    let mut list = list();

    list.filter.set_text("chain:c2");

    assert_eq!(ids(&list), ["c3"]);
}
