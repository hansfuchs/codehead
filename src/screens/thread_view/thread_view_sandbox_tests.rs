use super::*;
use ratatui::backend::TestBackend;

/// A view of a saved thread with ada and bob in the OS sandbox, 0 host.
fn view(name: &str) -> View {
    let mut thread = store::Thread::new(name, "task", Path::new("/tmp"), vec!["ada".into(), "bob".into()]);

    thread.sandbox = Some("os".into());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), name, tx);

    view.set_roster(
        ["ada", "bob"]
            .iter()
            .map(|name| crate::domain::agents::Agent {
                name: (*name).into(),
                harness: "claude".into(),
                ..Default::default()
            })
            .collect(),
    );
    view.agents.spawns.clear();

    view
}

fn key(view: &mut View, code: KeyCode) {
    view.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..buf.area.height)
        .map(|y| {
            (0..buf.area.width)
                .map(|x| buf[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `>sandbox` ⏎ in the prompt: its level open (1 row per agent + all), as drawn.
fn open_sandbox(view: &mut View) -> String {
    view.prompt.input.set_text(">sandbox");
    view.prompt.input.move_end();
    key(view, KeyCode::Enter);
    screen(view)
}

fn toast(view: &View) -> String {
    view.toast.as_ref().map(|(text, _)| text.clone()).unwrap_or_default()
}

#[test]
fn sandbox_lets_an_agent_out_of_this_threads_sandbox_and_its_card_says_so() {
    let mut view = view("sandbox-out");

    let menu = open_sandbox(&mut view);

    assert!(
        menu.contains("│ ada ") && menu.contains("│ bob ") && menu.contains("│ all agents "),
        "{menu}"
    );
    assert!(menu.contains("sandboxed") && menu.contains("0 of 2 outside"), "{menu}");

    key(&mut view, KeyCode::Enter);
    let after = screen(&mut view);

    assert_eq!(store::load(&view.id).unwrap().unsandboxed, ["ada"]);
    assert_eq!(toast(&view), "ada runs outside the sandbox in this thread");
    assert!(after.contains("⚠ unsandboxed"), "{after}");
    assert_eq!(view.prompt.input.text(), "");

    // `all agents`: bob out too; again: both back in
    open_sandbox(&mut view);
    key(&mut view, KeyCode::Up);
    key(&mut view, KeyCode::Enter);

    assert_eq!(store::load(&view.id).unwrap().unsandboxed, ["ada", "bob"]);

    open_sandbox(&mut view);
    key(&mut view, KeyCode::Up);
    key(&mut view, KeyCode::Enter);

    assert_eq!(store::load(&view.id).unwrap().unsandboxed, Vec::<String>::new());
    assert_eq!(toast(&view), "ada, bob run in the sandbox again in this thread");
    assert!(!screen(&mut view).contains("⚠ unsandboxed"));

    let _ = store::delete(&view.id);
}

#[test]
fn a_mid_turn_agent_stays_in_its_sandbox() {
    let mut view = view("sandbox-busy");

    view.thread.busy.insert("bob".into());
    open_sandbox(&mut view);
    key(&mut view, KeyCode::Down);
    key(&mut view, KeyCode::Enter);

    assert_eq!(toast(&view), "bob is mid-turn");
    assert_eq!(store::load(&view.id).unwrap().unsandboxed, Vec::<String>::new());

    let _ = store::delete(&view.id);
}
