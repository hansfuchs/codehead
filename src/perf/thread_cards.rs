//! The ctrl+p thread list: the card read (background) and the menu's open with its cards. Sized
//! like the owner's machine: 140 threads, 101 archived, logs of 600 KB.

use std::path::{Path, PathBuf};

use ratatui::{Terminal, backend::TestBackend};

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

/// ctrl+p: the menu with the cards of its snapshot + its 1st frame.
pub(super) fn menu_open() {
    let cards: Vec<_> = (0..THREADS)
        .map(|i| crate::ui::thread_card::Card {
            id: format!("{i:016x}"),
            title: format!("perf card {i}: a thread title of usual length"),
            state: if i < OPEN { "open" } else { "archived" }.into(),
            branch: format!("feat/perf-{i}"),
            repo: Some(Path::new("/r/repo").join(format!("{}", i % 5))),
            activity: 1_795_090_200_000 - i as u64 * 60_000,
            ..Default::default()
        })
        .collect();

    let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();

    bench(&format!("ctrl+p open {THREADS} cards"), || {
        let mut menu =
            crate::screens::quick_menu::Menu::new(Vec::new(), Some(cards[0].id.clone()), Vec::new(), cards.clone());

        term.draw(|frame| menu.render(frame, frame.area())).unwrap();
    });
}
