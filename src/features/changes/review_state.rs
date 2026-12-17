use super::{Act, View};

impl View {
    /// V: the reviewer reads the diff (on a thread; minutes for a big diff).
    pub(super) fn start_review(&mut self) -> Act {
        start_review_view(self)
    }

    pub(super) fn poll_review(&mut self) -> bool {
        let Some(rx) = &self.reviewer.reviewing else {
            return false;
        };
        let Ok(read) = rx.try_recv() else { return false };

        self.reviewer.reviewing = None;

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

fn start_review_view(view: &mut View) -> Act {
    let Some(by) = view.reviewer.runner.clone() else {
        return Act::Toast("review: off (setting review)".into());
    };

    if view.reviewer.reviewing.is_some() {
        return Act::Toast("review: on its way".into());
    }

    if view.changes.files.is_empty() {
        return Act::Toast("review: 0 uncommitted changes".into());
    }

    let (tx, rx) = crate::infra::bus::channel();
    let (id, dir, files) = (view.id.clone(), view.dir.clone(), view.changes.files.clone());

    std::thread::spawn(move || {
        let _ = tx.send(crate::features::changes::review::run(&id, &dir, &files, &by));
    });

    view.reviewer.reviewing = Some(rx);
    view.reviewer.review_error = None;
    view.layout.built = None;

    Act::Toast("review: on its way".into())
}
