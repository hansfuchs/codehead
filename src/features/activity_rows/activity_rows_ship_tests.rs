use super::*;
use crate::domain::ship_status;
use ratatui::crossterm::event::{KeyModifiers, MouseEventKind};
use ratatui::{Terminal, backend::TestBackend};

fn rows(row: &mut ShipRow, height: u16) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(70, height)).unwrap();

    terminal
        .draw(|frame| row.render(frame, Rect::new(0, 0, 70, height), 0))
        .unwrap();

    (0..height)
        .map(|y| (0..70).map(|x| terminal.backend().buffer()[(x, y)].symbol()).collect())
        .collect()
}

fn click(row: u16) -> MouseEvent {
    MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row,
        modifiers: KeyModifiers::NONE,
    }
}

/// A running check: 1 row with the check, its last output line; a click: the steps + output.
#[test]
fn the_row_shows_the_check_and_opens_its_output() {
    let thread = "shiprow-0001";

    ship_status::begin(thread, "`just check`");
    ship_status::output(thread, "   Compiling codehead v0.1.0");
    let mut row = ShipRow::new(thread);

    assert_eq!(row.rows(70, 20), 1);

    let drawn = rows(&mut row, 1);

    assert!(
        drawn[0].starts_with("◐ commit: `just check` runs · 0s · Compiling codehead"),
        "{drawn:?}"
    );

    assert!(row.mouse(click(0)));

    let height = row.rows(70, 20);
    let drawn = rows(&mut row, height).join("\n");

    assert!(
        drawn.contains("› check: `just check`") && drawn.contains("· message draft"),
        "{drawn}"
    );
    assert!(drawn.contains("Compiling codehead v0.1.0"), "{drawn}");
}

/// A broken draft stays as a red row with its error; `d` in the open box dismisses it.
#[test]
fn a_broken_ship_stays_until_d() {
    let thread = "shiprow-0002";

    ship_status::begin(thread, "0 check");
    ship_status::step(thread, Step::Draft);
    ship_status::end(thread, End::Broke("commit: off".into()));
    let mut row = ShipRow::new(thread);
    let drawn = rows(&mut row, 1);

    assert!(
        drawn[0].starts_with("✗ commit: message draft failed: commit: off"),
        "{drawn:?}"
    );

    row.mouse(click(0));
    let act = row.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE));

    assert_eq!(act, Some(Act::None));
    assert_eq!(row.rows(70, 20), 0);
}
