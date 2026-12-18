use super::*;
use crate::features::thread_list::Mode;

fn card(id: &str, activity: u64, edit: impl FnOnce(&mut Card)) -> Card {
    let mut card = Card {
        id: id.into(),
        state: "open".into(),
        activity,
        ..Default::default()
    };

    edit(&mut card);
    card
}

/// The thread the key opens from HERE.
fn next(cards: &[Card], here: Option<&str>) -> Option<String> {
    let mut list = ThreadList::new(Mode::Switch, here.map(String::from), None, cards.to_vec());

    list.next_that_waits().map(|card| card.id)
}

#[test]
fn with_0_waiting_the_key_goes_back_to_the_thread_before() {
    let cards = [
        card("here", 3, |_| {}),
        card("before", 1, |_| {}),
        card("old", 2, |_| {}),
    ];

    assert_eq!(next(&cards, Some("here")), None, "0 threads opened yet");

    for id in ["old", "before", "here"] {
        visited(id);
    }

    assert_eq!(next(&cards, Some("here")).as_deref(), Some("before"));
    assert_eq!(next(&cards, None).as_deref(), Some("here"), "the start screen");
}

#[test]
fn the_1_waiting_thread_is_next_and_from_it_the_way_back() {
    let cards = [
        card("here", 3, |_| {}),
        card("asks", 1, |card| card.agents.blocked = true),
    ];

    visited("here");
    visited("asks");

    assert_eq!(next(&cards, Some("here")).as_deref(), Some("asks"));
    assert_eq!(next(&cards, Some("asks")).as_deref(), Some("here"));
}

#[test]
fn several_waiting_threads_come_in_the_order_of_need_and_start_over() {
    let cards = [
        card("unread", 9, |card| card.unread = true),
        card("review", 8, |card| card.completion.review = true),
        card("asks-old", 1, |card| card.agents.blocked = true),
        card("asks", 2, |card| card.agents.blocked = true),
        card("idle", 10, |_| {}),
    ];
    let order = ["asks", "asks-old", "review", "unread", "asks"];

    assert_eq!(next(&cards, Some("idle")).as_deref(), Some("asks"));

    for pair in order.windows(2) {
        assert_eq!(next(&cards, Some(pair[0])).as_deref(), Some(pair[1]));
    }
}
