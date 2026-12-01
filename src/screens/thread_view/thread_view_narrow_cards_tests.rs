use super::*;
use ratatui::backend::TestBackend;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["archimedes".into(), "zarathustra".into()];
    view.sync_order();
    view.agents.spawns.clear();

    view
}

/// The cards drawn in a terminal of 40 columns: 1 card fits.
fn shown(view: &mut View) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(40, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();

    view.agents
        .slots
        .borrow()
        .iter()
        .map(|(name, _)| name.clone())
        .collect()
}

#[test]
fn a_narrow_box_shows_the_working_agent_first() {
    let mut view = view("narrowcards-0001");

    assert_eq!(shown(&mut view), ["archimedes"], "idle: the box order");

    view.thread.busy.insert("zarathustra".into());

    assert_eq!(shown(&mut view), ["zarathustra"], "zarathustra works: its card first");
    assert_eq!(view.agents.order, ["archimedes", "zarathustra"], "the box order stays");
}

#[test]
fn a_replacement_joins_at_the_front() {
    let mut view = view("narrowcards-0002");

    view.bring_front(&["nostradamus".to_string()]);
    view.agents.members = vec!["zarathustra".into(), "nostradamus".into()];
    view.sync_order();

    assert_eq!(view.agents.order, ["nostradamus", "zarathustra"]);
    assert_eq!(shown(&mut view), ["nostradamus"]);
}
