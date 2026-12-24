use super::tests::sub;
use super::*;
use ratatui::crossterm::event::KeyModifiers;

#[test]
fn another_key_closes_the_box_and_goes_on_d_asks_first() {
    let mut subagents = Subagents {
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };

    assert!(
        subagents
            .key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE), &[])
            .is_none(),
        "x: not the box's"
    );
    assert!(!subagents.popup.open);

    subagents.popup.open = true;

    assert!(matches!(
        subagents.key(
            KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE),
            &[sub("x", "ada", None)]
        ),
        Some(Act::None)
    ));
    assert!(subagents.armed.is_some() && subagents.popup.open);
}

#[test]
fn a_2nd_d_stops_only_the_subagent_of_the_1st() {
    let mut subagents = Subagents {
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let press = KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE);
    let (first, second) = (sub("x", "ada", None), sub("y", "ada", None));

    subagents.key(press, &[first, second.clone()]);

    // x ended between the 2 keys: y is current now
    let left = [second];

    assert!(matches!(subagents.key(press, &left), Some(Act::None)));
    assert!(matches!(subagents.key(press, &left), Some(Act::Stop(id)) if id == "y"));
}

#[test]
fn the_selected_subagent_scrolls_into_view() {
    let subs: Vec<Sub> = (0..12).map(|i| sub(&format!("s{i:02}"), "ada", None)).collect();
    let mut subagents = Subagents {
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 9)).unwrap();

    for _ in 0..11 {
        term.draw(|frame| subagents.render(frame, frame.area(), 0, &subs))
            .unwrap();
        subagents.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), &subs);
    }

    let selected = subagents.selected.clone().unwrap();

    term.draw(|frame| subagents.render(frame, frame.area(), 0, &subs))
        .unwrap();
    let rows: Vec<String> = term
        .backend()
        .buffer()
        .content()
        .chunks(60)
        .map(|row| row.iter().map(ratatui::buffer::Cell::symbol).collect())
        .collect();

    assert!(
        rows[..8].iter().any(|row| row.contains(&format!("job {selected}"))),
        "{selected}: {rows:#?}"
    );
}
