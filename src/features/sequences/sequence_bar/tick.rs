use super::{Duration, Instant, SequenceBar};

impl SequenceBar {
    /// Read the agent's sequence of thread ID again: every second, at once with FORCE (a sequence event came).
    pub(crate) fn tick(&mut self, id: &str, force: bool) -> bool {
        if !force && self.read_at.is_some_and(|read| read.elapsed() < Duration::from_secs(1)) {
            return false;
        }

        self.read_at = Some(Instant::now());

        let Some(thread) = crate::engine::store::load(id) else {
            return false;
        };

        self.sync(&thread, force)
    }
}
