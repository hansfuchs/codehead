use super::*;
use crate::domain::landed::Land;

fn card(edit: impl FnOnce(&mut Card)) -> Card {
    let mut card = Card {
        state: "open".into(),
        ..Default::default()
    };

    edit(&mut card);
    card
}

#[test]
fn a_question_comes_before_a_step_and_a_step_before_an_answer() {
    assert_eq!(card(|_| {}).need(), None);
    assert_eq!(card(|card| card.unread = true).need(), Some(Need::Unread));

    let review = card(|card| {
        card.unread = true;
        card.completion.review = true;
    });

    let waits = card(|card| {
        card.completion.review = true;
        card.completion.waits = true;
    });

    assert_eq!(review.need(), Some(Need::Review));
    assert_eq!(waits.need(), Some(Need::Blocked));
    assert!(Need::Blocked < Need::Review && Need::Review < Need::Unread);
}

/// A question counts in the middle of a turn; new words of an agent at work do not.
#[test]
fn an_agent_at_work_needs_the_owner_only_with_a_question() {
    let works = card(|card| {
        card.agents.busy = true;
        card.unread = true;
    });

    let asks = card(|card| {
        card.agents.busy = true;
        card.agents.blocked = true;
    });

    let monitors = card(|card| {
        card.agents.busy = true;
        card.agents.monitoring = true;
        card.unread = true;
    });

    assert_eq!(works.need(), None);
    assert_eq!(asks.need(), Some(Need::Blocked));
    assert_eq!(monitors.need(), Some(Need::Unread));
}

#[test]
fn archived_and_shipped_threads_need_nothing() {
    let archived = card(|card| {
        card.state = "archived".into();
        card.agents.blocked = true;
    });

    let shipped = card(|card| {
        card.land = Some(Land::Landed);
        card.unread = true;
        card.completion.review = true;
    });

    let marked = card(|card| {
        card.agents.blocked = true;
        card.mark = Some(crate::engine::store::Mark {
            state: crate::engine::store::MarkState::Shipped,
            at: 1,
        });
    });

    assert_eq!((archived.need(), shipped.need(), marked.need()), (None, None, None));
}

/// A plan thread has 0 code and its agents are done: with a flow gate it waits, it is not shipped.
#[test]
fn a_gate_keeps_a_thread_without_code_open() {
    let gate = card(|card| {
        card.land = Some(Land::NoCode);
        card.completion.done = true;
        card.completion.waits = true;
    });

    assert!(!gate.shipped());
    assert_eq!(gate.need(), Some(Need::Blocked));
    assert_eq!(crate::domain::thread_card::filter(&[gate], "is:blocked"), vec![0]);
}
