use super::*;
use ratatui::crossterm::event::KeyModifiers;
use ratatui::crossterm::event::{MouseButton, MouseEventKind};

fn kid(id: &str) -> Kid {
    Kid {
        id: id.into(),
        title: format!("job {id}"),
        agents: vec!["ADA".into()],
        start: crate::engine::now_ms(),
        busy: true,
        asking: false,
        watches: 0,
        steps: vec!["ADA: Bash git status".into()],
    }
}

#[test]
fn task_of_reads_the_sub_prefix_only() {
    assert_eq!(task_of(">sub @ADA #commit").as_deref(), Some("@ADA #commit"));
    assert_eq!(
        task_of("  >sub  split the diff\nmore").as_deref(),
        Some("split the diff\nmore")
    );
    assert_eq!(task_of(">sub").as_deref(), Some(""));
    assert_eq!(task_of(">subway"), None);
    assert_eq!(task_of("go >sub x"), None);
}

#[test]
fn the_row_shows_running_ones_and_goes_with_the_last() {
    let mut subthreads = SubThreads::default();

    assert_eq!(subthreads.rows(80, 20), 0);

    subthreads.started(kid("a"));
    subthreads.started(kid("b"));

    assert_eq!(subthreads.rows(80, 20), 1);

    // a click on the row opens the box: title rows + steps, a blank row between
    subthreads.popup.bar = Rect::new(0, 5, 80, 1);

    assert!(subthreads.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 3,
        row: 5,
        modifiers: KeyModifiers::NONE
    }));

    let lines: Vec<String> = subthreads
        .lines(76)
        .iter()
        .map(|line| line.spans.iter().map(|span| span.content.to_string()).collect())
        .collect();

    assert!(
        lines[0].starts_with("› job a") && lines[0].contains("@ADA") && lines[1].contains("↳ ADA: Bash git status"),
        "{lines:?}"
    );
    assert_eq!(subthreads.rows(80, 20), 1 + 2 + 5);
    assert_eq!(
        subthreads.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        Some(Act::None)
    );
    assert_eq!(
        subthreads.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
        Some(Act::None),
        "1st d: armed, 0 stop"
    );
    assert_eq!(
        subthreads.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)),
        Some(Act::Stop("b".into()))
    );

    // the last one ends: the box closes, the row goes
    subthreads.gone("a");
    subthreads.gone("b");

    assert!(!subthreads.popup.open && subthreads.rows(80, 20) == 0);
}

#[test]
fn an_open_ask_shows_and_enter_opens_the_sub_thread() {
    let event = |kind: Kind| store::Event {
        ts: 0,
        agent: Some("ADA".into()),
        kind,
    };

    let ask = || {
        event(Kind::Ask {
            id: "q1".into(),
            tool: "Bash".into(),
            input: serde_json::Value::Null,
        })
    };

    assert!(asking(&[ask()]));
    assert!(!asking(&[
        ask(),
        event(Kind::Answer {
            id: "q1".into(),
            allow: true,
            label: String::new()
        })
    ]));

    let mut subthreads = SubThreads::default();

    subthreads.started(Kid {
        asking: true,
        ..kid("a")
    });
    subthreads.popup.open = true;
    let lines: Vec<String> = subthreads
        .lines(90)
        .iter()
        .map(|line| line.spans.iter().map(|span| span.content.to_string()).collect())
        .collect();

    assert!(lines[0].contains("asks you · enter: open"), "{lines:?}");
    assert_eq!(
        subthreads.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Some(Act::Open("a".into()))
    );
}

#[test]
fn a_sub_thread_that_waits_on_a_monitor_says_so() {
    let mut subthreads = SubThreads::default();

    subthreads.started(Kid {
        busy: false,
        watches: 1,
        ..kid("a")
    });
    subthreads.popup.open = true;
    let lines: Vec<String> = subthreads
        .lines(90)
        .iter()
        .map(|line| line.spans.iter().map(|span| span.content.to_string()).collect())
        .collect();

    assert!(lines[0].contains("waits on 1 monitor"), "{lines:?}");
}

#[test]
fn steps_keep_the_last_texts_and_tools() {
    let event = |agent: &str, kind: Kind| store::Event {
        ts: 0,
        agent: Some(agent.into()),
        kind,
    };

    let events: Vec<store::Event> = (0..6)
        .map(|i| {
            event(
                "ADA",
                Kind::Text {
                    text: format!("step {i}\nmore"),
                },
            )
        })
        .chain([event("ADA", Kind::TurnStart)])
        .collect();

    let kept = steps(&events);

    assert_eq!(kept.len(), STEPS);
    assert_eq!(kept.last().map(String::as_str), Some("ADA: step 5"));
}

#[test]
fn an_ask_stays_open_while_another_agent_ends_its_turn() {
    let event = |agent: &str, kind: Kind| store::Event {
        ts: 0,
        agent: Some(agent.into()),
        kind,
    };

    let ask = || {
        event(
            "ADA",
            Kind::Ask {
                id: "q1".into(),
                tool: "Bash".into(),
                input: serde_json::Value::Null,
            },
        )
    };

    let end = |agent: &str| {
        let kind = serde_json::from_value(serde_json::json!({
            "kind": "turn_end", "cost": 0.0, "input": 0, "output": 0, "cache_read": 0, "cache_write": 0, "ctx": 0,
            "ctx_max": 0, "ms": 0
        }))
        .unwrap();

        event(agent, kind)
    };

    assert!(asking(&[ask(), end("BOB")]));
    assert!(!asking(&[ask(), end("ADA")]));
}

#[test]
fn keys_of_the_box_stop_the_armed_one_scroll_to_the_selection_and_pass_the_rest_on() {
    let press = |code: KeyCode| KeyEvent::new(code, KeyModifiers::NONE);
    let mut subthreads = SubThreads {
        kids: (0..12).map(|i| kid(&format!("k{i:02}"))).collect(),
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 9)).unwrap();

    subthreads.key(press(KeyCode::Char('d')));
    subthreads.kids.remove(0);

    assert_eq!(subthreads.key(press(KeyCode::Char('d'))), Some(Act::None));
    assert_eq!(subthreads.key(press(KeyCode::Char('d'))), Some(Act::Stop("k01".into())));

    term.draw(|frame| subthreads.render(frame, frame.area(), 0)).unwrap();

    for _ in 0..10 {
        subthreads.key(press(KeyCode::Down));
    }

    term.draw(|frame| subthreads.render(frame, frame.area(), 0)).unwrap();
    let screen: String = term
        .backend()
        .buffer()
        .content()
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect();

    assert!(screen.contains("› job k11"), "{screen}");
    assert_eq!(subthreads.key(press(KeyCode::Char('x'))), None);
    assert!(!subthreads.popup.open);
}
