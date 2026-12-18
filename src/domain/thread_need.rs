//! Why a thread waits for the owner: the order of the thread list, the next-thread key.

use crate::domain::thread_card::Card;

/// What a thread needs from the owner, most urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Need {
    /// A question, an agent that reported blocked, a flow gate.
    Blocked,
    /// A step is done, the next one waits.
    Review,
    /// An agent answered since the owner last looked.
    Unread,
}

impl Card {
    pub(crate) fn need(&self) -> Option<Need> {
        // the owner's mark wins over a question, work that just landed does not
        if self.archived() || (self.mark.is_some() && self.shipped()) {
            return None;
        }

        if self.agents.blocked {
            return Some(Need::Blocked);
        }

        if self.shipped() {
            return None;
        }

        if self.completion.waits {
            return Some(Need::Blocked);
        }

        // an agent at work writes all the time: its last words come with the turn's end
        if self.agents.busy && !self.agents.monitoring {
            return None;
        }

        if self.completion.review {
            return Some(Need::Review);
        }

        self.unread.then_some(Need::Unread)
    }
}

/// The 1 line that says what CARD waits for; SPEAKER: the agent of its last item.
pub(super) fn reason(card: &Card, speaker: Option<String>) -> Option<String> {
    match card.need()? {
        Need::Blocked | Need::Review => crate::domain::notifications::waits_for(&card.id),
        Need::Unread => speaker,
    }
}

#[cfg(test)]
#[path = "thread_need_tests.rs"]
mod tests;
