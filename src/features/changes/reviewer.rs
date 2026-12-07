use super::Receiver;

pub(super) struct Reviewer {
    /// The reviewer's findings, a review on its way, why 0, the runner (None: `off`).
    pub(super) review: Option<crate::features::changes::review::Review>,
    pub(super) reviewing: Option<Receiver<Result<crate::features::changes::review::Review, String>>>,
    pub(super) review_error: Option<String>,
    pub(super) runner: Option<crate::engine::side_jobs::Runner>,
}

impl Reviewer {
    pub(super) fn new(id: &str) -> Self {
        Self {
            review: crate::features::changes::review::cached(id),
            reviewing: None,
            review_error: None,
            runner: if cfg!(test) {
                None
            } else {
                crate::engine::side_jobs::runner_for(crate::engine::side_jobs::Job::Review, id)
                    .ok()
                    .flatten()
            },
        }
    }
}
