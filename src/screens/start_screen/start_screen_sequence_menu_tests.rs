use super::start_screen_tests::app_with;
use super::*;
use ratatui::backend::TestBackend;

fn press(app: &mut App, code: KeyCode) {
    app.key(KeyEvent::new(code, KeyModifiers::NONE));
}

fn screen(app: &mut App) -> String {
    let mut terminal = ratatui::Terminal::new(TestBackend::new(140, 50)).unwrap();

    terminal.draw(|frame| app.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer().clone();

    (0..50)
        .map(|y| {
            (0..140)
                .map(|x| buffer[(x, y)].symbol().to_string())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `f` on an agent card opens its sequences, then their steps; each agent keeps its own sequence.
#[test]
fn the_context_menu_on_a_card_opens_its_sequences_and_a_sequence_its_steps() {
    let mut app = app_with(None);

    app.sequence_selection.sequence_lib = crate::engine::sequences::Library::load(None);
    app.agent_list.agents.push(Agent {
        name: "zed".into(),
        harness: "claude".into(),
        ..Default::default()
    });
    app.sequence_selection.sequence_default = None;

    assert!(app.sequence_selection.sequence_lib.sequences.len() > 1 && app.agent_list.agents.len() > 1);

    app.compose.screen = Screen::Compose;
    app.tabs_focus = false;
    app.compose.field = Field::Agents;
    let _ = screen(&mut app);

    app.compose.pick_cursor = 1;
    the_context_menu_on_a_card_opens_its_sequences_and_a_sequence_its_steps_verify_steps(app);
}

fn the_context_menu_on_a_card_opens_its_sequences_and_a_sequence_its_steps_verify_steps(mut app: App) {
    let (agent, other) = (
        app.agent_list.agents[1].name.clone(),
        app.agent_list.agents[0].name.clone(),
    );

    // ctrl+. f → sequence of this agent: the sequences of the card under the cursor (f alone: 0 key)
    press(&mut app, KeyCode::Char('f'));

    assert!(app.sequence_selection.sequence_menu.is_none());

    // a wide screen: f went into the sidebar's agents filter
    press(&mut app, KeyCode::Backspace);

    app.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    press(&mut app, KeyCode::Char('f'));

    assert!(
        app.sequence_selection
            .sequence_menu
            .as_ref()
            .is_some_and(|menu| menu.sub.is_none() && menu.cursor == 0 && menu.agent == agent)
    );

    let text = screen(&mut app);
    let first = app.sequence_selection.sequence_lib.sequences[0].name.clone();

    assert!(
        text.contains(&format!("sequence of {agent}"))
            && text.contains(&format!("◆ {first}"))
            && text.contains("no sequence"),
        "{text}"
    );

    // ↓ to the 1st sequence: its preview beside the sequences at once
    press(&mut app, KeyCode::Down);
    let steps = app.sequence_steps(1);
    let preview = screen(&mut app);

    assert!(
        preview.contains("preview") && preview.contains(&format!("{first} · {} steps", steps.len())),
        "{preview}"
    );

    // enter: the rail takes the keys; ← back, → in, ↓ enter: sequence 1 from step 2
    press(&mut app, KeyCode::Enter);

    assert_eq!(
        app.sequence_selection
            .sequence_menu
            .as_ref()
            .and_then(|menu| menu.sub)
            .map(|sub| sub.0),
        Some(0)
    );

    press(&mut app, KeyCode::Left);

    assert!(
        app.sequence_selection
            .sequence_menu
            .as_ref()
            .is_some_and(|menu| menu.sub.is_none())
    );

    press(&mut app, KeyCode::Right);
    press(&mut app, KeyCode::Down);
    press(&mut app, KeyCode::Enter);

    assert!(app.sequence_selection.sequence_menu.is_none());
    the_context_menu_on_a_card_opens_its_sequences_and_a_sequence_its_steps_verify_cards(app, &agent, &other, &first);
}

fn the_context_menu_on_a_card_opens_its_sequences_and_a_sequence_its_steps_verify_cards(
    mut app: App,
    agent: &str,
    other: &str,
    first: &str,
) {
    assert_eq!(app.sequence_at(agent), (1, 1));
    assert!(
        app.compose.picks.iter().any(|pick| pick == agent),
        "a sequence picks the agent"
    );
    assert_eq!(app.sequence_at(other), (0, 0), "the other card keeps no sequence");

    let cards = screen(&mut app);

    println!("--- cards with sequences\n{cards}");

    assert!(
        cards.contains(&format!("◆ {first} › 2")) && cards.contains("no sequence"),
        "{cards}"
    );

    // esc in the dropdown closes it only
    app.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Esc);

    assert!(app.sequence_selection.sequence_menu.is_none() && app.outcome.is_none());

    // a click on a sequence opens its steps, a click on a step picks it
    app.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    press(&mut app, KeyCode::Enter);
    let _ = screen(&mut app);
    let (row, _) = *app.preview.regions.sequence_rows.iter().find(|(_, i)| *i == 2).unwrap();

    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: row.x + 2,
        row: row.y,
        modifiers: KeyModifiers::NONE,
    });

    assert!(
        app.sequence_selection
            .sequence_menu
            .as_ref()
            .is_some_and(|menu| menu.cursor == 2 && menu.sub.is_some())
    );

    let _ = screen(&mut app);
    let steps = &app.preview.regions.sequence_steps;
    let (result, _) = *steps.iter().find(|(_, i)| *i == 0).unwrap();

    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: result.x + 2,
        row: result.y,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(
        (app.sequence_at(agent), app.sequence_selection.sequence_menu.is_none()),
        ((2, 0), true)
    );

    // 0: 0 sequence at once
    app.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Char('0'));

    assert_eq!(app.sequence_at(agent), (0, 0));
}

/// The lead's default: the repo's last sequence, until a pick; other agents: 0 sequence.
#[test]
fn the_repos_last_sequence_is_the_leads_default_only() {
    let mut app = app_with(None);

    app.sequence_selection.sequence_lib = crate::engine::sequences::Library::load(None);
    app.agent_list.agents.push(Agent {
        name: "zed".into(),
        harness: "claude".into(),
        ..Default::default()
    });
    let slug = app.sequence_selection.sequence_lib.sequences[0].slug.clone();

    app.sequence_selection.sequence_default = Some(slug.clone());
    app.compose.picks = vec![
        app.agent_list.agents[1].name.clone(),
        app.agent_list.agents[0].name.clone(),
    ];
    let (lead, other) = (
        app.agent_list.agents[0].name.clone(),
        app.agent_list.agents[1].name.clone(),
    );

    assert_eq!(
        app.task_lead().as_deref(),
        Some(lead.as_str()),
        "the 1st pick in the cards' order"
    );
    assert_eq!(app.sequence_of(&lead).0, slug);
    assert_eq!(app.sequence_of(&other).0, "");

    app.sequence_selection
        .agent_sequences
        .insert(lead.clone(), (String::new(), 0));

    assert!(app.sequence_of(&lead).0.is_empty(), "no sequence picked: 0 default");
}

/// The setup tutorial's coach reads the owner's picks only: the repo's default sequence is not one.
#[test]
fn the_form_peek_holds_the_owners_picks_and_0_default() {
    let mut app = app_with(None);

    app.sequence_selection.sequence_lib = crate::engine::sequences::Library::load(None);
    app.sequence_selection.sequence_default = Some(app.sequence_selection.sequence_lib.sequences[0].slug.clone());
    app.compose.picks.clear();
    app.compose.screen = Screen::Compose;
    app.compose.prompt.set_text("a draft");
    app.focus_agents();
    let _ = screen(&mut app);

    assert!(app.form_peek().on_agents && app.form_peek().picks.is_empty() && app.form_peek().sequences.is_empty());

    press(&mut app, KeyCode::Char(' '));

    assert_eq!(app.form_peek().picks, ["amon"]);
    assert!(app.form_peek().sequences.is_empty(), "the default is not a pick");

    app.key(KeyEvent::new(KeyCode::Char('.'), KeyModifiers::CONTROL));
    press(&mut app, KeyCode::Char('f'));

    assert!(app.form_peek().menu);

    // the menu opens on the default. enter: the steps; enter again: the sequence from step 1
    press(&mut app, KeyCode::Enter);
    press(&mut app, KeyCode::Enter);
    let slug = &app.sequence_selection.sequence_lib.sequences[0].slug;

    assert_eq!(app.form_peek().sequences.get("amon"), Some(slug));
    assert!(!app.form_peek().menu);
}
