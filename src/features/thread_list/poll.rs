use super::{JobEnd, Pending, STATUS_FOR, ThreadList};

/// The shortest time between 2 reads of the cards on bus topics.
const READ_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

impl ThreadList {
    /// Reads, a job's end, the status's end. SHOWN: the list shows (reads every 2s).
    pub(crate) fn poll(&mut self, shown: bool) {
        poll_thread_list(self, shown);
    }

    /// The ends of the jobs. True: one ended.
    pub(crate) fn poll_jobs(&mut self) -> bool {
        let mut ends = Vec::new();

        self.job_state.jobs.retain(|rx| match rx.try_recv() {
            Ok(end) => {
                ends.push(end);
                false
            }
            Err(error) => error == std::sync::mpsc::TryRecvError::Empty,
        });

        let any = !ends.is_empty();

        for end in ends {
            self.finish(end);
        }

        any
    }

    /// A job archived or deleted the thread in view since the last call.
    pub(crate) fn take_home(&mut self) -> bool {
        std::mem::take(&mut self.job_state.home)
    }

    /// The next question of `later`, at a draw: only a question on the screen takes a yes.
    pub(super) fn ask_later(&mut self) {
        let state = &mut self.job_state;

        if state.pending.is_none() && state.actions.is_none() && self.form.is_none() && !state.later.is_empty() {
            state.pending = Some(state.later.remove(0));
        }
    }

    /// A job ended. Threads it held (work at risk): the 2nd question, its yes runs the job on them anyway.
    pub(super) fn finish(&mut self, end: JobEnd) {
        if !end.held.is_empty() {
            // the held cards back where they were (`show_at_once` moved them)
            let back = end
                .held
                .iter()
                .map(|(id, _)| (id.clone(), crate::engine::store::load(id).map(|thread| thread.state)));

            self.job_state.moved.extend(back);

            self.set_cards(self.cards.clone());
            self.job_state.later.push(Pending {
                act: end.act,
                ids: end.held.iter().map(|(id, _)| id.clone()).collect(),
                held: end.held,
            });
        }

        self.job_state.home |= end.home;
        self.done(end.text, end.err);
    }
}

fn take_read(cards: Vec<crate::ui::thread_card::Card>, thread_list: &mut ThreadList) {
    thread_list.card_reads.loading = None;

    // the 1st read after the last job's end: the store holds what the jobs did
    if thread_list.job_state.settle && thread_list.job_state.jobs.is_empty() {
        thread_list.job_state.settle = false;
        thread_list.job_state.moved.clear();
    }

    thread_list.set_cards(cards);
}

fn refresh_lands(lv: u64, thread_list: &mut ThreadList) {
    thread_list.card_reads.land_v = lv;
    let mut cards = thread_list.cards.clone();

    for card in &mut cards {
        card.land = crate::domain::landed::of(&card.id).or(card.land.take());
    }

    thread_list.set_cards(cards);
}

fn poll_thread_list(thread_list: &mut ThreadList, shown: bool) {
    if let Some(rx) = &thread_list.card_reads.loading
        && let Ok(cards) = rx.try_recv()
    {
        take_read(cards, thread_list);
    }

    // a thread's files changed (state, log, draft): the cards again (0 timer)
    for topic in thread_list.card_reads.topics.try_iter() {
        thread_list.card_reads.cards_due |= matches!(
            topic,
            crate::infra::bus::Topic::Thread(..) | crate::infra::bus::Topic::Rescan(_)
        );
    }

    // topics come in bursts (agents write their logs): max. 1 read of every card per `READ_EVERY`
    let due = match thread_list.card_reads.cards_at {
        None => true,
        Some(at) => thread_list.card_reads.cards_due && at.elapsed() >= READ_EVERY,
    };

    if shown && due && thread_list.card_reads.loading.is_none() && thread_list.card_reads.machine {
        thread_list.card_reads.cards_due = false;
        thread_list.reload();
    }

    // new landed states: on the cards at once (0 wait for the next card read)
    let lv = crate::domain::landed::version();

    if shown && lv != thread_list.card_reads.land_v {
        refresh_lands(lv, thread_list);
    }

    if shown {
        crate::domain::landed::visible();
    }

    thread_list.poll_jobs();

    if thread_list
        .job_state
        .status
        .as_ref()
        .is_some_and(|status| status.2.elapsed() > STATUS_FOR)
    {
        thread_list.job_state.status = None;
    }
}

#[cfg(test)]
#[path = "thread_list_jobs_tests.rs"]
mod tests;
