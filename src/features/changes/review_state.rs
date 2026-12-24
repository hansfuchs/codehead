use super::{Act, View};

impl View {
    /// V: the reviewer reads the diff (on a thread; minutes for a big diff).
    pub(super) fn start_review(&mut self) -> Act {
        let Some(by) = self.reviewer.runner.clone() else {
            return Act::Toast("review: off (setting review)".into());
        };

        if self.reviewer.reviewing.is_some() {
            return Act::Toast("review: on its way".into());
        }

        if self.changes.files.is_empty() {
            return Act::Toast("review: 0 uncommitted changes".into());
        }

        let (id, dir, files) = (self.id.clone(), self.dir.clone(), self.changes.files.clone());

        self.reviewer.reviewing = Some(crate::infra::bus::job(move || {
            crate::features::changes::review::run(&id, &dir, &files, &by)
        }));

        self.reviewer.review_error = None;
        self.layout.built = None;

        Act::Toast("review: on its way".into())
    }

    pub(super) fn poll_review(&mut self) -> bool {
        let Some(read) = crate::infra::bus::taken(&mut self.reviewer.reviewing) else {
            return false;
        };

        match read {
            Ok(review) => {
                self.operation_state.note = Some(format!(
                    "review: {}",
                    crate::domain::naming::counted(review.findings.len(), "finding")
                ));
                self.reviewer.review = Some(review);
            }
            Err(error) => self.reviewer.review_error = Some(error),
        }

        true
    }

    /// Drop finding I (dismissed or taken into the batch).
    pub(super) fn drop_finding(&mut self, i: usize) {
        if let Some(review) = self.reviewer.review.as_mut()
            && i < review.findings.len()
        {
            review.findings.remove(i);
            crate::features::changes::review::store(&self.id, review);
        }
    }
}
