//! The next-thread key: from thread to thread that waits for the owner, then back to where they
//! worked.

use super::{Card, ThreadList, thread_card};
use std::cell::RefCell;
use std::cmp::Reverse;

thread_local! {
    /// The threads opened in this run, the last one at the end.
    static VISITED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// `next_that_waits` found 0 threads.
pub(crate) const NONE_WAITS: &str = "0 threads wait for you";

/// Thread ID opens.
pub(crate) fn visited(id: &str) {
    VISITED.with_borrow_mut(|ids| {
        ids.retain(|seen| seen != id);
        ids.push(id.to_string());
    });
}

impl ThreadList {
    /// The thread the owner goes to next: the one after the thread in view in the order of need,
    /// of every repo; 0 others wait: the thread opened before this one.
    pub(crate) fn next_that_waits(&mut self) -> Option<Card> {
        // read in place: the last background read can be from before the thread's last answer
        if self.card_reads.machine {
            self.set_cards(thread_card::load());
        }

        let here = self.here.as_deref();
        let mut waiting: Vec<&Card> = self.cards.iter().filter(|card| card.need().is_some()).collect();

        waiting.sort_by_key(|card| (card.need(), Reverse(card.activity)));

        let next = waiting
            .iter()
            .position(|card| Some(card.id.as_str()) == here)
            .map_or(0, |at| (at + 1) % waiting.len());

        waiting
            .get(next)
            .copied()
            .filter(|card| Some(card.id.as_str()) != here)
            .or_else(|| last_visited(&self.cards, here))
            .cloned()
    }
}

/// The thread of CARDS opened last, not the one in view.
fn last_visited<'cards>(cards: &'cards [Card], here: Option<&str>) -> Option<&'cards Card> {
    VISITED.with_borrow(|ids| {
        ids.iter()
            .rev()
            .filter(|id| Some(id.as_str()) != here)
            .find_map(|id| cards.iter().find(|card| card.id == *id && !card.archived()))
    })
}

#[cfg(test)]
#[path = "thread_list_waiting_tests.rs"]
mod tests;
