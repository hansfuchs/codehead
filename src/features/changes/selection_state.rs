use super::{HashMap, LKey};

pub(super) struct SelectionState {
    /// The selected diff lines per path (space): a comment goes on them.
    pub(super) sel: HashMap<String, std::collections::BTreeSet<LKey>>,
}

impl SelectionState {
    pub(super) fn new() -> Self {
        Self { sel: HashMap::new() }
    }
}
