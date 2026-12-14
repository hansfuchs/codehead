use super::super::*;
use ratatui::backend::TestBackend;

/// The spaces of the tests: work (sky, 1 folder), personal (mauve, 1 folder, holds claude@home).
fn spaces() -> Vec<crate::domain::spaces::Space> {
    [("work", "sky", ""), ("personal", "mauve", "claude@home")]
        .into_iter()
        .map(|(id, color, held)| crate::domain::spaces::Space {
            id: id.into(),
            name: id.into(),
            color: color.into(),
            roots: vec![format!("~/projects/{id}")],
            subscriptions: [held]
                .into_iter()
                .filter(|key| !key.is_empty())
                .map(String::from)
                .collect(),
            ..Default::default()
        })
        .collect()
}

/// A saved thread of SPACE in the OS sandbox with ada (0 sandbox: OFF) and bob, 0 host.
fn view(name: &str, space: Option<&str>, off: bool) -> View {
    let mut thread = store::Thread::new(name, "task", Path::new("/tmp"), vec!["ada".into(), "bob".into()]);

    thread.sandbox = Some("os".into());
    thread.space = space.map(String::from);
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(&thread.id, Path::new("/tmp"), name, tx);

    view.agents.spaces = spaces();
    view.set_roster(
        ["ada", "bob"]
            .iter()
            .map(|name| crate::domain::agents::Agent {
                name: (*name).into(),
                harness: "claude".into(),
                unsandboxed: off && *name == "ada",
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

fn toast(view: &View) -> String {
    view.toast.as_ref().map_or_default(|(text, _)| text.clone())
}

#[test]
fn a_thread_of_a_space_has_its_chip_in_the_bar_in_the_space_color() {
    let mut view = view("space-chip", Some("work"), false);

    let mut term = Terminal::new(TestBackend::new(120, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();
    let bar: String = (0..120).map(|x| buf[(x, 0)].symbol().to_string()).collect();
    let mark = (0..120).find(|&x| buf[(x, 0)].symbol() == "▪");

    assert!(bar.contains("space-chip  ▪ work"), "after the title: {bar}");
    assert!(!bar.contains("personal"), "{bar}");
    assert_eq!(
        mark.map(|x| buf[(x, 0)].fg),
        Some(crate::ui::space_filter::color("sky"))
    );

    let _ = store::delete(&view.id);
}

#[test]
fn a_thread_of_0_space_has_0_chip() {
    let mut view = view("space-chip-none", None, false);

    let rows = screen(&mut view);

    assert!(!rows.lines().next().unwrap_or_default().contains('▪'), "{rows}");

    let _ = store::delete(&view.id);
}

#[test]
fn the_access_panel_reads_the_other_spaces_hidden_with_their_folders() {
    let mut view = view("space-access", Some("work"), false);

    view.open_access();
    let rows = screen(&mut view);

    assert!(rows.contains("other spaces"), "{rows}");
    assert!(rows.contains("hidden · personal: 1 folder"), "{rows}");
    assert!(!rows.contains("work: 1 folder"), "{rows}");

    let _ = store::delete(&view.id);
}

#[test]
fn an_agent_with_0_sandbox_waits_on_sandbox_and_its_card_says_other_spaces_visible() {
    let mut view = view("space-wall-7", Some("work"), true);

    let card = screen(&mut view);

    assert!(card.contains("⚠ sandbox off · other spaces visible"), "{card}");

    view.prompt.input.set_text(">sandbox");
    view.prompt.input.move_end();
    key(&mut view, KeyCode::Enter);
    let menu = screen(&mut view);

    assert!(
        menu.contains("0 sandbox · other spaces visible: enter confirms"),
        "{menu}"
    );

    key(&mut view, KeyCode::Enter);

    assert!(store::load(&view.id).unwrap().outside_sandbox("ada"));
    assert_eq!(toast(&view), "ada runs outside the sandbox in this thread");

    let _ = store::delete(&view.id);
}

#[test]
fn a_thread_of_0_space_keeps_the_old_unsandboxed_badge() {
    let mut view = view("space-wall-none", None, true);

    view.prompt.input.set_text(">sandbox");
    view.prompt.input.move_end();
    key(&mut view, KeyCode::Enter);
    let menu = screen(&mut view);

    assert!(menu.contains("0 sandbox: profile / setting"), "{menu}");
    assert!(!menu.contains("other spaces visible"), "{menu}");

    let _ = store::delete(&view.id);
}

#[test]
fn a_spawn_refused_for_0_subscription_asks_for_a_free_one_or_a_sign_in() {
    let mut view = view("space-ask", Some("work"), false);
    let accounts = ["claude@ops", "claude@home", "codex@ops"].map(String::from);

    let opened = view.ask_subscription(
        "send: 0 claude subscription in space work: settings › spaces › work",
        &accounts,
    );
    let rows = screen(&mut view);

    assert!(opened);
    assert!(
        rows.contains("\n  0 claude subscription · pick 1"),
        "the head names the space: {rows}"
    );
    assert!(
        rows.contains("add Claude Code (ops)") && rows.contains("+ sign in claude for work"),
        "{rows}"
    );
    assert!(!rows.contains("(home)"), "held by personal: {rows}");
    assert!(!rows.contains("Codex"), "another harness: {rows}");

    let _ = store::delete(&view.id);
}

#[test]
fn another_send_error_asks_nothing() {
    let mut view = view("space-ask-other", Some("work"), false);

    let opened = view.ask_subscription("send: thread gone", &[]);

    assert!(!opened);
    assert!(view.thread.asks.is_empty());

    let _ = store::delete(&view.id);
}

#[test]
fn a_pick_closes_the_ask_and_a_space_without_a_file_says_why() {
    let mut view = view("space-ask-pick", Some("space-ask-0-file"), false);

    view.ask_subscription("0 claude subscription in space space-ask-0-file: …", &[]);
    screen(&mut view);
    key(&mut view, KeyCode::Enter);

    assert!(view.agents.space_ask.is_none());
    assert!(view.thread.asks.is_empty());
    assert!(view.panes.outside.is_none(), "0 sign-in after a failed add");
    assert!(toast(&view).starts_with("✕ subscription · "), "{}", toast(&view));

    let _ = store::delete(&view.id);
}

/// VIEW drawn on a WIDTH x HEIGHT screen, its thread deleted after.
fn buffer(mut view: View, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let _ = store::delete(&view.id);

    term.backend().buffer().clone()
}

/// The dump's thread view of work: its chip in the bar.
pub(crate) fn bar_chip(width: u16, height: u16) -> ratatui::buffer::Buffer {
    buffer(view("dump-chip", Some("work"), false), width, height)
}

/// The dump's ask: 0 claude subscription in work, 1 free (ops).
pub(crate) fn ask_card(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut view = view("dump-ask", Some("work"), false);
    let accounts = ["claude@ops", "claude@home"].map(String::from);

    view.ask_subscription(
        "send: 0 claude subscription in space work: settings › spaces › work",
        &accounts,
    );

    buffer(view, width, height)
}

/// The dump's agent ada with 0 sandbox in a thread of work: its card.
pub(crate) fn sandbox_off_card(width: u16, height: u16) -> ratatui::buffer::Buffer {
    buffer(view("dump-wall", Some("work"), true), width, height)
}

/// The dump's chat sidebar of a thread of work: its thread list with the space row.
pub(crate) fn sidebar_space_row(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut view = view("dump-sidebar", Some("work"), false);
    let cards = [
        ("work", "fix the deploy"),
        ("personal", "plan the trip"),
        ("", "read the logs"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (space, title))| crate::ui::thread_card::Card {
        id: if i == 0 {
            view.id.clone()
        } else {
            format!("other-000{i}")
        },
        title: title.into(),
        state: "open".into(),
        space: Some(space).filter(|id| !id.is_empty()).map(String::from),
        ..Default::default()
    })
    .collect();
    let mut list = crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some(view.id.clone()),
        None,
        cards,
    );

    list.spaces = spaces();
    view.sidebar.list = Some(list);
    crate::ui::space_filter::set_pick(None);

    buffer(view, width, height)
}
