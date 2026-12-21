use super::*;
use ratatui::backend::TestBackend;

/// A thread of SPACE; its roster: amos (any space), pip (personal only), wren (work only).
fn view(id: &str, space: Option<&str>) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.space = space.map(String::from);
    view.agents.roster = [("amos", None), ("pip", Some("personal")), ("wren", Some("work"))]
        .into_iter()
        .map(|(name, only)| crate::domain::agents::Agent {
            name: name.into(),
            harness: "claude".into(),
            space: only.map(String::from),
            ..Default::default()
        })
        .collect();
    view
}

fn typed(view: &mut View, text: &str) {
    for character in text.chars() {
        view.key(KeyEvent::new(KeyCode::Char(character), KeyModifiers::NONE));
    }
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(TestBackend::new(100, 30)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..30)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn mention_on_a_work_thread_hides_a_personal_agent_and_shows_any_space_ones() {
    crate::engine::sequences::fixtures::install();

    let mut view = view("mention-space-0001", Some("work"));

    typed(&mut view, "hi @");
    let rows = screen(&mut view);

    assert!(view.mention_open());
    assert!(rows.contains("amos") && rows.contains("wren"), "{rows}");
    assert!(!rows.contains("pip"), "a personal agent on a work thread: {rows}");
}

#[test]
fn mention_of_a_personal_agent_on_a_work_thread_completes_nothing() {
    crate::engine::sequences::fixtures::install();

    let mut view = view("mention-space-0002", Some("work"));

    typed(&mut view, "hi @pi");
    view.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    assert!(!view.mention_open());
    assert_eq!(view.prompt.input.text().trim_end(), "hi @pi");
}

#[test]
fn mention_on_a_member_of_another_space_still_shows_it() {
    crate::engine::sequences::fixtures::install();

    let mut view = view("mention-space-0003", Some("work"));

    view.agents.members = vec!["pip".into()];
    typed(&mut view, "hi @pi");
    view.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));

    assert_eq!(view.prompt.input.text(), "hi @pip ");
}

#[test]
fn mention_on_a_thread_of_0_space_shows_every_agent() {
    crate::engine::sequences::fixtures::install();

    let mut view = view("mention-space-0004", None);

    typed(&mut view, "hi @");
    let rows = screen(&mut view);

    assert!(
        rows.contains("amos") && rows.contains("pip") && rows.contains("wren"),
        "{rows}"
    );
}
