use super::*;
use ratatui::backend::TestBackend;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/tmp"), "t", tx);

    view.agents.members = vec!["ada".into(), "zed".into()];
    view.agents.roster = ["ada", "zed", "nova"]
        .iter()
        .map(|name| crate::domain::agents::Agent {
            name: (*name).into(),
            harness: "claude".into(),
            ..Default::default()
        })
        .collect();
    view.sync_order();
    view.agents.spawns.clear();
    view.sync_flowbars();

    view
}

fn key(view: &mut View, code: KeyCode, modifiers: KeyModifiers) {
    view.key(KeyEvent::new(code, modifiers));
}

/// Shift+tab from the prompt: the agents of the sidebar (drawn 1st: the sidebar is on screen).
fn to_agents(view: &mut View) {
    screen(view);
    key(view, KeyCode::BackTab, KeyModifiers::NONE);
}

fn screen(view: &mut View) -> String {
    let mut term = Terminal::new(TestBackend::new(140, 40)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..40)
        .map(|y| (0..140).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn tab_highlights_an_agent_and_its_menu_opens_above_it() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0000");

    view.prompt.input.set_text("draft");
    to_agents(&mut view);

    assert_eq!(
        view.agents.agents_focus.as_ref().map(|focus| focus.at),
        Some(0),
        "the lead first"
    );

    let text = screen(&mut view);

    println!("--- agents box\n{text}");

    assert!(
        text.contains("@ada")
            && text.contains("flow")
            && text.contains("remove")
            && text.contains("replace with")
            && text.contains("0 flow: pick one"),
        "{text}"
    );

    // →: the next agent; letters and digits never reach the prompt
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);

    assert_eq!(view.agents.agents_focus.as_ref().map(|focus| focus.at), Some(1));

    key(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "draft");
    assert!(screen(&mut view).contains("@zed"));

    // esc: the prompt again
    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.agents.agents_focus.is_none());

    key(&mut view, KeyCode::Char('!'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "draft!");
}

#[test]
fn flow_opens_that_agents_flow_picker_and_sets_it_for_that_agent() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0001");

    to_agents(&mut view);
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);

    assert!(view.agents.agents_focus.is_none(), "the flow box has the keys");

    let text = screen(&mut view);

    assert!(text.contains("pick a flow for @zed"), "{text}");

    // a flow, then its start step: flow_set for zed
    for character in "bug fix".chars() {
        key(&mut view, KeyCode::Char(character), KeyModifiers::NONE);
    }

    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);
    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);
    let op = view
        .ops
        .borrow()
        .iter()
        .find(|recorded| recorded["op"] == "flow_set")
        .cloned()
        .unwrap();

    assert_eq!(
        (op["flow"].as_str(), op["agent"].as_str()),
        (Some("bug-fix"), Some("zed"))
    );
}

#[test]
fn remove_asks_a_2nd_enter_and_replace_picks_an_agent_off_the_thread() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0002");

    to_agents(&mut view);
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    key(&mut view, KeyCode::Char('2'), KeyModifiers::NONE);

    assert!(screen(&mut view).contains("d again: remove @zed"));
    assert!(!view.ops.borrow().iter().any(|recorded| recorded["op"] == "leave"));

    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);
    let op = view
        .ops
        .borrow()
        .iter()
        .find(|recorded| recorded["op"] == "leave")
        .cloned()
        .unwrap();

    assert_eq!(op["agent"].as_str(), Some("zed"));
    assert!(view.agents.agents_focus.is_none());

    // replace with: the agents 0 on the thread (nova)
    to_agents(&mut view);
    key(&mut view, KeyCode::Char('3'), KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(
        text.contains("replace @ada with") && text.contains("nova") && !text.contains("│ zed"),
        "{text}"
    );

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(
        view.agents
            .agents_focus
            .as_ref()
            .is_some_and(|focus| focus.replace.is_none()),
        "esc: back to the menu"
    );

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);

    assert!(view.agents.agents_focus.is_none(), "esc: the prompt");
}

#[test]
fn double_d_removes_the_agent_under_the_cursor() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0006");

    to_agents(&mut view);
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    key(&mut view, KeyCode::Char('d'), KeyModifiers::NONE);

    assert!(screen(&mut view).contains("d again: remove @zed"));
    assert!(!view.ops.borrow().iter().any(|recorded| recorded["op"] == "leave"));

    key(&mut view, KeyCode::Char('d'), KeyModifiers::NONE);
    let left = view
        .ops
        .borrow()
        .iter()
        .any(|recorded| recorded["op"] == "leave" && recorded["agent"] == "zed");

    assert!(left);
}

/// ctrl+p: per agent of the thread 3 rows (flow, remove, replace with), the agents box's actions.
#[test]
fn the_menu_has_the_agents_box_actions_per_agent() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0004");

    view.open_menu();

    let mut term = Terminal::new(TestBackend::new(110, 50)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();
    let text: String = (0..50)
        .map(|y| (0..110).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>() + "\n")
        .collect();

    assert!(
        text.contains("@zed: flow (0 flow)") && text.contains("@ada: remove"),
        "{text}"
    );

    // zed's flow row: its flow box on the flows
    view.menu_action(crate::screens::quick_menu::Action::Command(AGENT_ITEMS + 3));

    assert!(
        view.menu.is_none()
            && view
                .flowbars
                .iter()
                .find(|bar| bar.agent == "zed")
                .is_some_and(crate::features::flows::flow_bar::FlowBar::is_open)
    );

    // zed's remove row: the agents box on zed, remove armed (enter removes)
    view.menu_action(crate::screens::quick_menu::Action::Command(AGENT_ITEMS + 4));

    assert!(
        view.agents
            .agents_focus
            .as_ref()
            .is_some_and(|focus| focus.at == 1 && focus.cur == 1 && focus.armed)
    );

    key(&mut view, KeyCode::Enter, KeyModifiers::NONE);

    assert!(
        view.ops
            .borrow()
            .iter()
            .any(|recorded| recorded["op"] == "leave" && recorded["agent"] == "zed")
    );

    // ada's replace row: the replace picker
    view.menu_action(crate::screens::quick_menu::Action::Command(AGENT_ITEMS + 2));

    assert!(
        view.agents
            .agents_focus
            .as_ref()
            .is_some_and(|focus| focus.at == 0 && focus.replace.is_some())
    );
}

/// A message at a gate of a non-lead agent: it goes to that agent, the gate stays.
#[test]
fn a_message_at_a_gate_goes_to_the_waiting_agent() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0005");

    view.flowbars[1].state = Some(crate::engine::flows::run::FlowState {
        flow: "chore".into(),
        title: "chore".into(),
        wait: Some(crate::engine::flows::run::Wait::Gate),
        ..Default::default()
    });
    view.sync_flow_ask();
    view.prompt.input.set_text("also cover X");

    // ctrl+enter from the prompt: the gate's picker is not asked
    key(&mut view, KeyCode::Enter, KeyModifiers::CONTROL);
    let op = view
        .ops
        .borrow()
        .iter()
        .find(|recorded| recorded["op"] == "prompt")
        .cloned()
        .unwrap();

    assert_eq!(op["to"], json!(["zed"]), "{op}");
    assert!(!view.ops.borrow().iter().any(|recorded| recorded["op"] == "flow_answer"));
    assert!(view.agents.reply_to.is_none());

    // an @name in the message: that agent too, the waiting agent first
    view.prompt.input.set_text("check with @ada first");

    assert_eq!(view.recipients(), ["zed", "ada"], "the prompt's border names both");

    key(&mut view, KeyCode::Enter, KeyModifiers::CONTROL);
    let op = view
        .ops
        .borrow()
        .iter()
        .rev()
        .find(|recorded| recorded["op"] == "prompt")
        .cloned()
        .unwrap();

    assert_eq!(op["to"], json!(["zed", "ada"]), "{op}");
}

/// ctrl+f, then another view: the view gets the keys, 0 hidden search bar takes them.
#[test]
fn a_view_switch_takes_the_keys_from_the_search_bar() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0006");

    key(&mut view, KeyCode::Char('f'), KeyModifiers::CONTROL);
    key(&mut view, KeyCode::Char('x'), KeyModifiers::NONE);
    key(&mut view, KeyCode::F(5), KeyModifiers::NONE);

    assert!(view.panes.pane == Pane::Files && !view.find.focus);

    key(&mut view, KeyCode::Char('j'), KeyModifiers::NONE);

    assert_eq!(view.find.input.text(), "x", "j went to the files view");
}

/// The menu's agent rows keep their agent when the order changes before the pick.
#[test]
fn menu_agent_rows_keep_their_agent_after_a_join() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0007");

    view.open_menu();

    // nova joins at the front while the menu is open
    view.agents.members.insert(0, "nova".into());
    view.agents.order.insert(0, "nova".into());
    view.menu_action(crate::screens::quick_menu::Action::Command(AGENT_ITEMS + 4));
    let focus = view.agents.agents_focus.clone().unwrap();

    assert_eq!(
        view.agents.order[focus.at], "zed",
        "row 2 of the menu: zed, not the new 2nd"
    );
}

#[test]
fn tab_gives_the_prompt_back_from_another_view() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0003");

    key(&mut view, KeyCode::F(5), KeyModifiers::NONE);

    assert!(!view.panes.prompt_focus);

    while !view.panes.prompt_focus {
        key(&mut view, KeyCode::Tab, KeyModifiers::NONE);
    }

    key(&mut view, KeyCode::Char('a'), KeyModifiers::NONE);

    assert_eq!(view.prompt.input.text(), "a");
}

#[test]
fn a_click_on_the_row_of_a_closed_flow_box_keeps_it_closed() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0005");

    view.open_flow("ada", false);
    let open = screen(&mut view);
    let row = open.lines().position(|line| line.contains("◆ @ada")).unwrap();

    view.flowbars[0].close();
    screen(&mut view);
    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 4,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    });

    assert!(view.flowbars.iter().all(|flow| !flow.is_open()), "0 flow box opens");
}

#[test]
fn ctrl_e_is_the_prompt_line_end_0_tool_runs() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0007");

    key(&mut view, KeyCode::Char('e'), KeyModifiers::CONTROL);

    // the tool runs: ctrl+. → o
    assert!(!view.stream.all_runs);
}

/// ctrl+. on an agent: its flow row has the key f, f opens that agent's flow picker.
#[test]
fn f_in_the_agent_context_menu_opens_that_agents_flow_picker() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0009");

    to_agents(&mut view);
    key(&mut view, KeyCode::Right, KeyModifiers::NONE);
    key(&mut view, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let menu = screen(&mut view);

    assert!(
        menu.lines().any(|line| line.contains("flow") && line.contains(" f │")),
        "{menu}"
    );

    key(&mut view, KeyCode::Char('f'), KeyModifiers::NONE);
    let text = screen(&mut view);

    assert!(text.contains("pick a flow for @zed"), "{text}");
}

/// The host scans $HOME before a spawn: the agent's card says `scanning…`, then `working…`
/// once its turn starts.
#[test]
fn scanning_shows_on_the_card_until_the_turn_starts() {
    let mut view = view("agentsbox-scan");
    let event = |kind| store::Event {
        ts: 1,
        agent: Some("ada".into()),
        kind,
    };

    view.prompt.input.set_text("draft");
    view.thread.push(&event(store::Kind::Scan { done: false }));

    let text = screen(&mut view);

    assert!(text.contains("scanning…"), "{text}");

    view.thread.push(&event(store::Kind::Scan { done: true }));
    view.thread.push(&event(store::Kind::TurnStart));

    let text = screen(&mut view);

    assert!(!text.contains("scanning…") && text.contains("working…"), "{text}");
}

#[test]
fn a_replacement_joins_at_the_front() {
    let mut view = view("agentsbox-replace");

    view.bring_front(&["nova".to_string()]);
    view.agents.members = vec!["zed".into(), "nova".into()];
    view.sync_order();

    assert_eq!(view.agents.order, ["nova", "zed"]);
}

/// alt+t: the threads take the keys, alt+t / esc: back where they were; hidden, the sidebar shows
/// while its threads have the keys; the prompt's text stays.
#[test]
fn the_sidebar_key_goes_there_and_back() {
    crate::engine::flows::fixtures::install();

    let mut view = view("agentsbox-0005");

    view.prompt.input.set_text("draft");
    key(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);
    screen(&mut view);

    assert_eq!(view.region(), Region::View, "alt+3: the keys in the view");

    for back in [
        (KeyCode::Char('t'), KeyModifiers::ALT),
        (KeyCode::Esc, KeyModifiers::NONE),
    ] {
        key(&mut view, KeyCode::Char('t'), KeyModifiers::ALT);
        screen(&mut view);

        assert!(view.sidebar.shown());
        assert_eq!(view.region(), Region::Threads);

        key(&mut view, back.0, back.1);
        screen(&mut view);

        assert!(view.sidebar.shown(), "back: 0 hide");
        assert_eq!(view.region(), Region::View);
    }

    // quick → b: hidden; the older key peeks at it
    key(&mut view, KeyCode::Char('m'), KeyModifiers::ALT);
    key(&mut view, KeyCode::Char('b'), KeyModifiers::NONE);
    screen(&mut view);

    assert!(!view.sidebar.shown());

    key(&mut view, KeyCode::Char('p'), KeyModifiers::CONTROL);
    screen(&mut view);

    assert!(view.sidebar.shown());
    assert_eq!(view.region(), Region::Threads);

    key(&mut view, KeyCode::Esc, KeyModifiers::NONE);
    screen(&mut view);

    assert!(!view.sidebar.shown(), "the peek ends with its keys");
    assert_eq!(view.region(), Region::View);
    assert_eq!(view.prompt.input.text(), "draft");

    crate::ui::sidebar::toggle();
}

/// alt+3 from the agents box and on the shown tab with the keys in the prompt: the view has them.
#[test]
fn a_tabs_key_gives_its_view_the_keys_from_every_region() {
    let mut view = view("agentsbox-0006");

    key(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);

    for region in [Region::Prompt, Region::Agents, Region::Threads] {
        view.set_region(region);
        key(&mut view, KeyCode::Char('3'), KeyModifiers::ALT);

        assert_eq!(view.region(), Region::View);
    }
}
