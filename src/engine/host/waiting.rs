//! Messages that wait (the setup, a sub-thread, a compaction): thread.json keeps them, a host that ends loses 0 text.

use super::{Host, store};

impl Host {
    /// Every waiting message goes to thread.json (0 write without a change).
    pub(super) fn save_waiting(&self) {
        let carrying = self
            .carrying
            .iter()
            .flat_map(|(agent, texts)| texts.iter().map(|text| (agent.clone(), text.clone())));
        let waiting: Vec<(String, String)> = self.queue.iter().chain(&self.held).cloned().chain(carrying).collect();

        if self.thread().is_ok_and(|thread| thread.waiting != waiting) {
            let _ = store::update(&self.id, move |thread| thread.waiting = waiting);
        }
    }

    /// The messages the last host held: they go now, or wait again.
    pub(super) fn restore_waiting(&mut self, thread: &store::Thread) {
        self.later.extend(thread.waiting.iter().cloned());

        // off first: a host that dies after this line never sends them twice
        self.save_waiting();
        self.deliver_later();
    }

    /// AGENT leaves: its messages go to its replacement TO (empty: 0), its limit wait and what it was told end.
    pub(super) fn leave_waiting(&mut self, agent: &str, to: &str) {
        self.cancel_resume(agent);
        self.told.remove(agent);

        let carried = self.carrying.remove(agent).unwrap_or_default();

        if !to.is_empty() {
            self.later
                .extend(carried.into_iter().map(|text| (to.to_string(), text)));
        }

        for list in [&mut self.queue, &mut self.held, &mut self.later] {
            readdress(list, agent, to);
        }

        self.save_waiting();
    }

    /// AGENT's restart compaction ended (its summary is saved, or its old session goes on): its messages go out.
    pub(super) fn carried(&mut self, agent: &str) {
        let Some(texts) = self.carrying.remove(agent) else {
            return;
        };

        // a fresh session knows 0 thread facts
        self.told.remove(agent);
        self.save_waiting();
        self.later
            .extend(texts.into_iter().map(|text| (agent.to_string(), text)));
        self.deliver_later();
    }
}

/// The messages of AGENT in LIST go to TO; an empty TO: out of the list.
fn readdress(list: &mut Vec<(String, String)>, agent: &str, to: &str) {
    list.retain(|(name, _)| !to.is_empty() || name != agent);

    for (name, _) in list.iter_mut().filter(|(name, _)| name == agent) {
        *name = to.to_string();
    }
}

#[cfg(test)]
#[path = "host_waiting_tests.rs"]
mod tests;
