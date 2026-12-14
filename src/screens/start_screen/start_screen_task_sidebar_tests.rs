use super::*;

fn agent(name: &str, harness: &str) -> Agent {
    Agent {
        name: name.into(),
        harness: harness.into(),
        ..Default::default()
    }
}

/// A compose form with 3 agents, drawn wide (the sidebar shows).
fn wide_app() -> App {
    let mut app = test_app();

    app.compose.screen = Screen::Compose;
    app.agent_list.agents = vec![
        agent("paimon", "codex"),
        agent("lilith", "claude"),
        agent("amon", "claude"),
    ];
    app.compose.picks.clear();
    app.compose.pick_cursor = 0;

    // the devices of a machine with the OS sandbox, 0 provider: the owner's settings stay out
    app.compose.sidebar.devices = Some(crate::domain::devices::list(&crate::infra::sandbox::Tier::Os, &[]));
    let _ = drawn(&mut app, 160, 48);

    app
}

fn typed(app: &mut App, text: &str) {
    for typed in text.chars() {
        key(app, KeyCode::Char(typed), KeyModifiers::NONE);
    }
}

#[test]
fn a_wide_form_lists_devices_and_agents_left_and_drops_its_agents_grid() {
    let mut app = wide_app();

    let rows = drawn(&mut app, 160, 48);

    assert!(app.compose.sidebar.shown());
    assert!(rows.lines().nth(2).unwrap().starts_with("  devices"), "{rows}");
    assert!(rows.contains(" ◉ this machine"), "{rows}");
    assert!(rows.contains("agents · 0 picked"), "{rows}");
    assert!(rows.contains("lilith") && rows.contains("amon"), "{rows}");
    assert!(!rows.contains("1st starts the thread"), "{rows}");
    assert_eq!(app.preview.regions.task_agents, Rect::default());

    let narrow = drawn(&mut app, 100, 48);

    assert!(!app.compose.sidebar.shown());
    assert!(!narrow.contains(" devices"), "{narrow}");
}

#[test]
fn the_agents_filter_keeps_the_matches_and_space_picks_in_order() {
    let mut app = wide_app();

    app.compose.field = Field::Agents;
    typed(&mut app, "cla");

    assert_eq!(app.shown_agents(), [1, 2]);
    assert_eq!(app.compose.pick_cursor, 1);

    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);

    assert_eq!(app.compose.picks, ["lilith", "amon"]);

    let rows = drawn(&mut app, 160, 48);

    assert!(rows.contains("lilith 1") && rows.contains("amon 2"), "{rows}");
    assert!(!rows.contains("paimon"), "{rows}");

    // ↓ past the last match: the next field; esc clears the filter, the form keeps the keys
    key(&mut app, KeyCode::Down, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Notes);

    app.compose.field = Field::Agents;
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert_eq!(app.compose.sidebar.agent_filter, "");
    assert!(app.compose.screen == Screen::Compose);
}

#[test]
fn a_picked_device_goes_into_the_new_thread() {
    let mut app = wide_app();

    app.compose.prompt.set_text("Fix the deploy script");
    app.compose.picks = vec!["lilith".into()];
    app.compose.field = Field::Agents;
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Devices);

    typed(&mut app, "dock");
    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);

    assert_eq!(app.compose.sidebar.device.as_deref(), Some("container"));

    let rows = drawn(&mut app, 160, 48);

    assert!(rows.contains(" ◉ container"), "{rows}");

    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);

    match app.outcome {
        Some(Outcome::New { device, .. }) => assert_eq!(device.map(|tier| tier.label()).as_deref(), Some("container")),
        _ => panic!("0 new thread"),
    }
}

#[test]
fn a_click_picks_a_device_and_toggles_an_agent() {
    let mut app = wide_app();

    let (row, device) = app.compose.sidebar.regions.devices[1];
    let (card, i) = app.compose.sidebar.regions.agents[2];

    for at in [row, card] {
        app.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: at.x + 2,
            row: at.y,
            modifiers: KeyModifiers::NONE,
        });
    }

    assert_eq!(app.compose.sidebar.device_cursor, device);
    assert!(app.compose.sidebar.device.is_some());
    assert_eq!(app.compose.picks, [app.agent_list.agents[i].name.clone()]);
    assert!(app.compose.field == Field::Agents);
}

#[test]
fn the_sidebar_agents_animate_only_while_the_sidebar_shows() {
    let mut app = wide_app();

    assert!(
        app.avatars_on_screen(),
        "the sidebar sprites animate: the loop wakes at 30 fps"
    );

    let _ = drawn(&mut app, 100, 48);

    assert!(!app.avatars_on_screen());
}

#[test]
fn the_menu_of_a_sidebar_agent_opens_right_of_the_sidebar_at_its_card() {
    let mut app = wide_app();

    app.compose.field = Field::Agents;
    app.compose.pick_cursor = 1;
    let _ = drawn(&mut app, 160, 48);
    let (card, _) = *app
        .compose
        .sidebar
        .regions
        .agents
        .iter()
        .find(|(_, i)| *i == 1)
        .unwrap();

    let place = draw::context_menu_place(&mut app, Rect::new(0, 0, 160, 48));

    assert!(
        matches!(place, crate::ui::context_menu::Place::Beside(parent, y) if parent == app.compose.sidebar.rect && y == card.y),
        "{place:?}"
    );
}

#[test]
fn tab_walks_the_tabs_row_the_sidebar_and_the_form() {
    let mut app = wide_app();

    app.tabs_focus = true;
    key(&mut app, KeyCode::Tab, KeyModifiers::NONE);

    assert!(!app.tabs_focus);
    assert!(app.compose.field == Field::Devices, "tab: the sidebar's 1st field");

    key(&mut app, KeyCode::Tab, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Prompt, "tab: the form's 1st field");

    key(&mut app, KeyCode::BackTab, KeyModifiers::NONE);

    assert!(
        app.compose.field == Field::Devices,
        "shift+tab: back where tab left the sidebar"
    );
}

#[test]
fn left_from_the_form_enters_the_sidebar_on_the_picked_agent_and_right_leaves_it() {
    let mut app = wide_app();

    app.compose.picks = vec!["amon".into()];
    app.compose.field = Field::Prompt;
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Agents);
    assert_eq!(app.compose.pick_cursor, 2, "the picked agent: amon");

    key(&mut app, KeyCode::Right, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Prompt);

    app.compose.field = Field::Repo;
    key(&mut app, KeyCode::BackTab, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Agents);
    assert_eq!(app.compose.pick_cursor, 2);
}

#[test]
fn left_and_shift_tab_return_where_tab_or_right_left_the_sidebar() {
    let mut app = wide_app();

    app.compose.field = Field::Agents;
    app.compose.pick_cursor = 0;
    key(&mut app, KeyCode::Up, KeyModifiers::NONE);
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Prompt);

    app.compose.field = Field::Repo;
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Devices);

    app.compose.field = Field::Agents;
    key(&mut app, KeyCode::Tab, KeyModifiers::NONE);
    key(&mut app, KeyCode::BackTab, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Agents);
    assert_eq!(app.compose.pick_cursor, 0, "the agents cursor stays");
}

#[test]
fn left_inside_the_task_text_moves_the_text_cursor() {
    let mut app = wide_app();

    app.compose.field = Field::Prompt;
    typed(&mut app, "ab");
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Prompt);
    assert_eq!(app.compose.prompt.cursor(), (0, 1));

    key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    key(&mut app, KeyCode::Left, KeyModifiers::NONE);

    assert!(app.compose.field == Field::Agents);
}

#[test]
fn the_flow_menu_of_a_sidebar_agent_opens_right_of_the_sidebar_at_its_card() {
    let mut app = wide_app();

    app.compose.field = Field::Agents;
    app.compose.pick_cursor = 2;
    let _ = drawn(&mut app, 160, 48);

    app.open_flow_menu();
    let _ = drawn(&mut app, 160, 48);
    let (card, _) = *app
        .compose
        .sidebar
        .regions
        .agents
        .iter()
        .find(|(_, i)| *i == 2)
        .unwrap();

    let menu = app.preview.regions.flow_menu;

    assert_eq!(menu.x, app.compose.sidebar.rect.right(), "{menu:?}");
    assert_eq!(menu.y, card.y, "the menu's top at its card: {menu:?} {card:?}");
}

#[test]
fn the_devices_filter_has_a_blank_row_below() {
    let mut app = wide_app();

    let out = drawn(&mut app, 160, 48);
    let lines: Vec<&str> = out.lines().collect();
    let filter = lines.iter().position(|line| line.contains("› filter")).unwrap();

    assert!(lines[filter + 1][..40].trim().is_empty(), "{out}");
    assert!(lines[filter + 2].contains("this machine"), "{out}");
}

/// ctrl+p: the sidebar off (the form takes its columns, the focus stays), ctrl+p: on, the
/// sidebar takes the keys; ctrl+p: off, the keys back on the title; its text stays.
#[test]
fn ctrl_p_hides_and_shows_the_sidebar_and_moves_the_focus() {
    let mut app = wide_app();

    app.compose.field = Field::Title;
    typed(&mut app, "fix");
    key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    let hidden = drawn(&mut app, 160, 48);

    assert!(!app.compose.sidebar.shown(), "{hidden}");
    assert!(!hidden.contains(" ◉ this machine"), "{hidden}");
    assert!(hidden.contains("fix"), "{hidden}");
    assert!(app.compose.field == Field::Title, "hidden: the focus stays");

    key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);
    let shown = drawn(&mut app, 160, 48);

    assert!(app.compose.sidebar.shown(), "{shown}");
    assert!(shown.contains("fix"), "{shown}");
    assert!(app.compose.field == Field::Agents, "shown: the sidebar has the keys");

    key(&mut app, KeyCode::Char('p'), KeyModifiers::CONTROL);

    assert!(app.compose.field == Field::Title, "hidden: the keys back on the title");
}
