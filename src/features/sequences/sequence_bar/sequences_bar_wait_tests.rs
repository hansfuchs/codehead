use super::*;
use crate::engine::sequences::run::Past;

fn waiting_bar(wait: Wait) -> SequenceBar {
    let mut bar = SequenceBar::new("ada");

    bar.state = Some(SequenceState {
        sequence: "chore".into(),
        title: "chore".into(),
        wait: Some(wait),
        ..Default::default()
    });
    bar
}

#[test]
fn a_loop_at_its_max_asks_1_more_round_or_move_on() {
    crate::engine::sequences::fixtures::install();

    let mut bar = waiting_bar(Wait::LoopMax);
    let ask = bar.wait_ask().unwrap();

    assert_eq!(ask.tool, WAIT_TOOL);
    assert!(ask.id.starts_with("flow:ada:chore:0:loop"));

    let names: Vec<String> = ask.options().into_iter().map(|option| option.1).collect();

    assert_eq!(
        names,
        ["1 more round", "move on"],
        "0 reply row: ctrl+enter sends a message"
    );

    assert!(matches!(bar.wait_answer("next"), Some(Act::Answer(choice)) if choice == "next"));
    assert!(bar.wait_ask().is_none(), "answered: 0 wait");
}

#[test]
fn two_d_presses_remove_the_sequence_x_does_not() {
    crate::engine::sequences::fixtures::install();

    let press = |bar: &mut SequenceBar, key: char| bar.key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE));
    let mut bar = SequenceBar::new("ada");

    bar.state = Some(SequenceState {
        sequence: "chore".into(),
        title: "chore".into(),
        ..Default::default()
    });
    bar.popup_state.open = true;
    bar.popup_state.mode = Mode::Steps;

    assert!(bar.frame_text().1.contains("d d: remove"));

    // x: 0 effect
    assert!(matches!(press(&mut bar, 'x'), Some(Act::None)));
    assert!(bar.state.is_some() && bar.popup_state.open);

    // d: armed; another key between: 0 removal; d d: the sequence goes
    assert!(matches!(press(&mut bar, 'd'), Some(Act::None)));

    press(&mut bar, 'x');

    assert!(matches!(press(&mut bar, 'd'), Some(Act::None)));
    assert!(bar.state.is_some());
    assert!(matches!(press(&mut bar, 'd'), Some(Act::Host("flow_clear", _))));
    assert!(bar.state.is_none() && !bar.popup_state.open);
}

#[test]
fn a_click_on_a_row_of_the_pop_up_is_its_enter() {
    crate::engine::sequences::fixtures::install();

    let mut bar = SequenceBar::new("ada");
    let row = Rect::new(0, 4, 20, 1);

    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 4,
        modifiers: KeyModifiers::NONE,
    };

    bar.open();
    bar.popup_state.popup = Rect::new(0, 1, 40, 10);
    bar.popup_state.rows = vec![(row, 1)];

    assert!(matches!(bar.mouse(click), Some(Act::None)));
    assert!(matches!(&bar.popup_state.mode, Mode::Start(slug) if *slug == bar.lib.sequences[1].slug));

    bar.popup_state.rows = vec![(row, 0)];

    assert!(matches!(bar.mouse(click), Some(Act::Host("flow_set", _))));
    assert!(!bar.popup_state.open);
}

#[test]
fn a_guest_the_roster_lacks_does_not_run_the_step_in_the_bar() {
    let mut bar = SequenceBar::new("ada");
    let review = Resolved {
        title: "review".into(),
        agent: "DNA".into(),
        ..Default::default()
    };

    bar.state = Some(SequenceState {
        sequence: "guested".into(),
        title: "guested".into(),
        ..Default::default()
    });
    bar.nodes = vec![review];

    let line = |bar: &SequenceBar| {
        bar.bar_line(200)
            .0
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>()
    };

    assert!(line(&bar).contains("review · @DNA runs it"), "{}", line(&bar));
    assert!(bar.card_line().unwrap().0.contains("@DNA runs it"));

    bar.absent = vec!["DNA".into()];

    assert!(!line(&bar).contains("runs it"), "{}", line(&bar));
    assert!(!bar.card_line().unwrap().0.contains("runs it"));
}

#[test]
fn a_gate_codehead_skipped_shows_what_held_and_2_facts_count_as_such() {
    let sequence = sequences::parse_sequence(
        "ship",
        "name = \"ship\"\n[[step]]\nid = \"checks\"\nrun = \"checks\"\n[[step]]\nid = \"review\"\ntext = \"review\"\noutput = \"verdict\"\n[[step]]\nask = \"look?\"\nskip_when = { checks = \"passed\", review = \"pass\" }\n[[step]]\ndo = \"pr\"\n",
    )
    .unwrap();
    let mut bar = SequenceBar::new("ada");

    bar.nodes = sequences::resolve(&sequence, &Library::default());

    let tags = |run: &SequenceState, bar: &SequenceBar| {
        let row = super::draw_helpers::step_row(run, 2, &bar.nodes[2], bar);

        (row.mark.0, row.tags.into_iter().map(|tag| tag.0).collect::<Vec<_>>())
    };

    let mut run = SequenceState {
        node: 3,
        ..Default::default()
    };

    assert_eq!(tags(&run, &bar).1, ["skips when 2 facts hold"]);

    run.history.push(crate::engine::sequences::run::Past {
        node: 2,
        title: "look?".into(),
        how: "skipped · checks passed · review pass".into(),
        ms: 0,
    });
    let (mark, skipped) = tags(&run, &bar);

    assert_eq!(mark, "⤼");
    assert_eq!(skipped, ["skipped · checks passed · review pass", "0s"]);
}

fn ship_bar(at: usize, history: Vec<Past>) -> SequenceBar {
    let node = |id: &str, kind: Kind| Resolved {
        id: id.into(),
        title: id.into(),
        kind,
        ..Default::default()
    };
    let mut bar = SequenceBar::new("ada");

    bar.name = "ship".into();
    bar.nodes = vec![
        node("implement", Kind::Agent),
        node("checks", Kind::Check),
        node("review", Kind::Agent),
        node("ok", Kind::If),
        node("fix", Kind::Agent),
    ];
    bar.state = Some(SequenceState {
        sequence: "ship".into(),
        node: at,
        history,
        ..Default::default()
    });

    bar
}

fn past(node: usize, how: &str) -> Past {
    Past {
        node,
        title: String::new(),
        how: how.into(),
        ms: 0,
    }
}

fn bar_text(bar: &SequenceBar, width: u16) -> String {
    bar.bar_line(width)
        .0
        .iter()
        .map(|span| span.content.to_string())
        .collect()
}

#[test]
fn the_bar_draws_the_steps_as_a_strip_and_drops_their_titles_when_narrow() {
    let bar = ship_bar(2, vec![past(0, "done"), past(1, "skipped")]);

    let full = bar_text(&bar, 80);
    let marks = bar_text(&bar, 40);
    let count = bar_text(&bar, 25);

    assert_eq!(full, "ship · @ada  ✓ implement ─ – checks ─ ● review ─ ◇ ok ─ ◆ fix");
    assert_eq!(marks, "ship · @ada  ✓ – ● review ◇ ◆");
    assert_eq!(count, "● 3/5 review");
}

#[test]
fn steps_a_run_never_ran_draw_a_dash_not_a_check() {
    let bar = ship_bar(2, Vec::new());

    let line = bar_text(&bar, 40);

    assert_eq!(line, "ship · @ada  – – ● review ◇ ◆");
}

#[test]
fn the_wait_names_no_step_the_strip_already_names() {
    let mut bar = ship_bar(2, vec![past(0, "done"), past(1, "done")]);

    bar.state.as_mut().unwrap().wait = Some(Wait::Gate);
    let line = bar_text(&bar, 200);

    assert!(line.ends_with("⏸ review ─ ◇ ok ─ ◆ fix  gate: answer below"), "{line}");
}

#[test]
fn a_step_inside_a_loop_that_went_round_says_its_round() {
    let mut bar = ship_bar(0, Vec::new());

    bar.nodes[3].branch = Some(crate::engine::sequences::Branch {
        when: Vec::new(),
        whole: false,
        yes: None,
        otherwise: Some((0, 3)),
    });
    bar.state.as_mut().unwrap().rounds.insert("ok".into(), 1);
    let inside = bar_text(&bar, 25);

    bar.state.as_mut().unwrap().node = 4;
    let past_it = bar_text(&bar, 25);

    assert_eq!(inside, "● 1/5 implement · round 2/3");
    assert_eq!(past_it, "● 5/5 fix");
}

#[test]
fn the_findings_sit_under_the_verdict_that_failed_in_run_order() {
    crate::engine::sequences::fixtures::install();

    let mut bar = ship_bar(3, Vec::new());
    let run = bar.state.as_mut().unwrap();

    // ids that sort the review before the check: the rows still follow the run
    bar.nodes[1].id = "z-checks".into();
    bar.nodes[2].id = "a-review".into();
    run.wait = Some(Wait::Call);
    run.facts.insert("z-checks".into(), "passed".into());
    run.facts.insert("a-review".into(), "fail".into());
    run.findings = vec![crate::engine::sequences::Finding {
        file: "src/host.rs".into(),
        line: 127,
        text: "run lost".into(),
    }];
    let ask = bar.wait_ask().unwrap();

    assert_eq!(
        ask.input["evidence"].as_str().unwrap(),
        "- ✓ checks · passed\n- ✗ review · fail\n  - src/host.rs:127 run lost"
    );
}

#[test]
fn a_run_stopped_over_budget_says_where_it_stopped() {
    let mut bar = ship_bar(
        3,
        vec![past(0, "done"), past(1, "done"), past(2, "done"), past(3, "stopped")],
    );

    bar.state.as_mut().unwrap().finished = true;
    let row = bar_text(&bar, 80);
    let card = bar.card_line().unwrap().0;

    assert_eq!(
        (row.as_str(), card.as_str()),
        ("ship · stopped at 4/5", "ship stopped at 4/5")
    );
}

#[test]
fn from_80_percent_of_its_budget_the_bar_counts_the_minutes() {
    let now = crate::engine::now_ms();
    let mut bar = ship_bar(2, vec![past(0, "done"), past(1, "done")]);
    let run = bar.state.as_mut().unwrap();

    run.budget_ms = 90 * 60_000;
    run.started = now - 74 * 60_000;
    let late = bar_text(&bar, 200);

    bar.state.as_mut().unwrap().started = now - 60 * 60_000;
    let early = bar_text(&bar, 200);

    assert!(late.ends_with("◆ fix · 74/90 min"), "{late}");
    assert!(!early.contains("min"), "{early}");
}

#[test]
fn over_budget_the_owner_goes_on_without_a_limit_or_stops() {
    crate::engine::sequences::fixtures::install();

    let mut bar = ship_bar(2, vec![past(0, "done"), past(1, "done")]);
    let run = bar.state.as_mut().unwrap();

    run.wait = Some(Wait::Budget);
    run.why = Some("the run took 94 of its 90 min · 2 of 5 steps done".into());
    let ask = bar.wait_ask().unwrap();
    let names: Vec<String> = ask.options().into_iter().map(|option| option.1).collect();
    let row = bar_text(&bar, 50);

    assert_eq!(
        ask.input["question"],
        "the run took 94 of its 90 min · 2 of 5 steps done: go on with “review”?"
    );
    assert_eq!(names, ["go on · no limit for the rest of the run", "stop the sequence"]);
    assert_eq!(row, "⏸ 3/5 review  over budget: answer below");
}
