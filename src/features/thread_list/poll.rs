use super::{Act, JobEnd, Pending, STATUS_FOR, ThreadList};

/// The shortest time between 2 reads of the cards on bus topics.
const READ_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

impl ThreadList {
    /// Reads, a job's end, the status's end. SHOWN: the list shows (reads every 2s).
    pub(crate) fn poll(&mut self, shown: bool) {
        poll_thread_list(self, shown);
    }

    /// A job ended. Threads it held (work at risk): the 2nd question, its yes archives them anyway.
    pub(super) fn finish(&mut self, end: JobEnd) {
        if !end.held.is_empty() {
            // the held cards back where they were (`show_at_once` moved them)
            let back = end
                .held
                .iter()
                .map(|(id, _)| (id.clone(), crate::engine::store::load(id).map(|thread| thread.state)));

            self.job_state.moved.extend(back);

            self.set_cards(self.cards.clone());
            self.job_state.pending = Some(Pending {
                act: Act::Archive,
                ids: end.held.iter().map(|(id, _)| id.clone()).collect(),
                held: end.held,
            });
        }

        self.done(end.text, end.err);
    }
}

fn take_read(cards: Vec<crate::ui::thread_card::Card>, thread_list: &mut ThreadList) {
    thread_list.card_reads.loading = None;

    // the 1st read after the job's end: the store holds what the job did
    if std::mem::take(&mut thread_list.job_state.settle) {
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

    // topics come in bursts (agents at work write their logs): 1 read of every card per
    // `READ_EVERY` at most, never 1 read right after the other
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

    if let Some(rx) = &thread_list.job_state.job
        && let Ok(end) = rx.try_recv()
    {
        thread_list.job_state.job = None;
        thread_list.finish(end);
    }

    if thread_list
        .job_state
        .status
        .as_ref()
        .is_some_and(|status| status.2.elapsed() > STATUS_FOR)
    {
        thread_list.job_state.status = None;
    }
}
