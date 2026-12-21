use super::{SequencesTab, Sub};

impl SequencesTab {
    pub(super) fn load_sequence(&mut self) {
        self.sequence = self
            .list()
            .get(self.at)
            .and_then(|&i| self.lib.sequences.get(i))
            .cloned()
            .filter(|_| self.sub == Sub::Sequences);
        self.node = 0;
        self.rail_off = 0;
    }
}
