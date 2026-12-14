//! The sidebar's thread list: the card read (background). Sized
//! like the owner's machine: 140 threads, 101 archived, logs of 600 KB.

use std::path::PathBuf;

use super::{bench, fixture};
use crate::engine::store;

/// The owner's threads: 140, 39 open.
const THREADS: usize = 140;
const OPEN: usize = 39;

struct CardsFixture {
    root: PathBuf,
    ids: Vec<String>,
}

impl Drop for CardsFixture {
    fn drop(&mut self) {
        for id in &self.ids {
            let _ = store::delete(id);
        }

        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// THREADS threads in the test data dir, each with a 600 KB log (240 turns).
fn threads() -> CardsFixture {
    let root = std::env::temp_dir().join(format!("codehead-perf-cards-{}", std::process::id()));

    std::fs::create_dir_all(&root).unwrap();

    let log: Vec<u8> = fixture::events(240)
        .iter()
        .flat_map(|event| {
            let mut line = serde_json::to_vec(event).unwrap();

            line.push(b'\n');
            line
        })
        .collect();

    let ids = (0..THREADS)
        .map(|i| {
            let mut thread = store::Thread::new(&format!("perf card {i}"), "task", &root, vec!["ada".into()]);

            if i >= OPEN {
                thread.state = "archived".into();
            }

            thread.save().unwrap();
            std::fs::write(store::events_path(&thread.id), &log).unwrap();
            thread.id
        })
        .collect();

    CardsFixture { root, ids }
}

/// The background read of every card (`thread_card::load`): cold (1st read of the process) and
/// warm (0 log changed). Its end puts the cards on screen.
pub(super) fn read() {
    let fixture = threads();

    bench(&format!("card read {THREADS} threads"), || {
        let cards = crate::domain::thread_card::load();

        assert!(cards.len() >= fixture.ids.len());
        cards
    });
}
