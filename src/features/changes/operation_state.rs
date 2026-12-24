use super::Receiver;

pub(super) struct OperationState {
    /// The CI fix message on its way.
    pub(super) ci: Option<Receiver<Result<String, String>>>,
    pub(super) outbox: Vec<String>,
    /// A git step on its way, and what the last one did (the thread view shows it).
    pub(super) op: Option<Receiver<Result<String, String>>>,
    pub(super) note: Option<String>,
    /// The commit message box gets this after the git step on its way ends well.
    pub(super) prefill: Option<String>,
    /// The git step on its way pushes: PUSHING is its own.
    pub(super) pushes: bool,
    /// The git step on its way is a commit: its message, back in the box when it fails.
    pub(super) message: Option<String>,
    pub(super) committed: bool,
}

impl OperationState {
    pub(super) fn new() -> Self {
        Self {
            ci: None,
            outbox: Vec::new(),
            op: None,
            note: None,
            prefill: None,
            pushes: false,
            message: None,
            committed: false,
        }
    }
}
