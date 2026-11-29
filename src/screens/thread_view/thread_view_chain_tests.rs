use super::super::{Exit, View};
use crate::domain::lineage::{BRANCH, HANDOFF};
use crate::engine::store::Thread;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::path::Path;

fn saved(title: &str, parent: Option<&Thread>, relation: &str, created: u64) -> Thread {
    let mut thread = Thread::new(title, "task", Path::new("/tmp"), Vec::new());

    thread.created = created;

    if let Some(parent) = parent {
        thread.parent = Some(parent.id.clone());
        thread.relation = Some(relation.into());
        thread.chain = Some(crate::domain::lineage::chain_of(parent));
    }

    thread.save().unwrap();
    thread
}

fn row0(view: &mut View) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(120, 30)).unwrap();

    terminal.draw(|frame| view.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    (0..120).map(|x| buffer[(x, 0)].symbol().to_string()).collect()
}

#[test]
fn the_bar_shows_the_chain_and_brackets_walk_it() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = saved("stacks: but spike", None, "", 1);
    let next = saved("stacks: forge trait", Some(&root), HANDOFF, 2);
    let _fork = saved("stacks: gh-stack spike", Some(&root), BRANCH, 3);
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&next.id, Path::new("/tmp"), &next.title, tx);

    let bar = row0(&mut view);

    assert!(bar.contains("↑ 1 earlier · ⑂ 1 branch"), "{bar}");
    assert!(
        matches!(view.thread.items.first(), Some(crate::features::chat::Item::Note { text, .. }) if text.starts_with("continues stacks: but spike")),
        "the chat's 1st row"
    );

    let ended = view.key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE));

    assert!(ended && matches!(&view.exit, Exit::Open { id, .. } if *id == root.id));

    // a typed prompt keeps the brackets
    view.prompt.input.insert("see ");
    view.key(KeyEvent::new(KeyCode::Char('['), KeyModifiers::NONE));

    assert_eq!(view.prompt.input.text(), "see [");
}

#[test]
fn a_click_on_the_chain_opens_it_in_the_menu() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let root = saved("deploy: fix", None, "", 1);
    let next = saved("deploy: fix (cont.)", Some(&root), HANDOFF, 2);
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&next.id, Path::new("/tmp"), &next.title, tx);

    row0(&mut view);
    let rect = view.chain.rect.unwrap();

    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + 1,
        row: rect.y,
        modifiers: KeyModifiers::NONE,
    });

    let menu = view.menu.as_ref().unwrap();

    assert_eq!(menu.tab, crate::screens::quick_menu::Tab::Threads);
    assert_eq!(menu.list.query(), format!("chain:{}", root.id));
}
