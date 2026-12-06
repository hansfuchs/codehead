//! The owner's mark on a thread: its status by hand, where the derived one (git, the agents'
//! reports) is wrong. Open: in the open section, never stale, 0 auto-archive, until the owner
//! changes it. Shipped: in the shipped section until its agents work again.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MarkState {
    Open,
    Shipped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Mark {
    pub state: MarkState,
    /// When the owner set it, unix ms.
    pub at: u64,
}

impl Mark {
    /// The mark counts for a thread whose last agent item came at LAST (unix ms). A shipped
    /// mark ends with the 1st agent item after it: new work is open work.
    pub(crate) fn holds(&self, last: Option<u64>) -> bool {
        self.state == MarkState::Open || last.is_none_or(|item| item <= self.at)
    }
}

#[cfg(test)]
#[path = "mark_tests.rs"]
mod tests;
