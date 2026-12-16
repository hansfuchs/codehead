use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::Rect;

use super::{DatePicker, Day, Picked};

fn day(year: i32, month: u8, date: u8) -> Day {
    Day { year, month, date }
}

fn press(picker: &mut DatePicker, code: KeyCode) -> Picked {
    picker.key(KeyEvent::from(code))
}

fn draw(picker: &mut DatePicker) -> Vec<String> {
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(40, 16)).unwrap();

    term.draw(|frame| picker.draw(frame, Rect::new(2, 1, 12, 1), frame.area(), "from"))
        .unwrap();
    let buf = term.backend().buffer().clone();

    (0..16)
        .map(|y| (0..40).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

fn mouse(picker: &mut DatePicker, kind: MouseEventKind, column: u16, row: u16) -> Picked {
    picker.mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

/// A click on TEXT of the popup (its 2nd cell).
fn click(picker: &mut DatePicker, text: &str) -> Picked {
    let rows = draw(picker);
    let (row, line) = rows
        .iter()
        .enumerate()
        .find(|(_, line)| line.contains(text))
        .expect("the text is in the popup");
    let column = line[..line.find(text).unwrap()].chars().count() as u16 + 1;

    mouse(picker, MouseEventKind::Down(MouseButton::Left), column, row as u16)
}

#[test]
fn days_step_over_months_years_and_leap_days() {
    assert_eq!(day(2026, 12, 31).plus_days(1), day(2027, 1, 1));
    assert_eq!(day(2024, 3, 1).plus_days(-1), day(2024, 2, 29));
    assert_eq!(day(2026, 3, 1).plus_days(-1), day(2026, 2, 28));
    assert_eq!(day(2026, 1, 31).plus_months(1), day(2026, 2, 28));
    assert_eq!(day(2026, 1, 15).plus_months(-1), day(2025, 12, 15));
    assert_eq!(day(2024, 2, 29).plus_months(12), day(2025, 2, 28));

    // 2026-11-29: a Sunday; 1970-01-01: a Thursday
    assert_eq!(day(2026, 11, 29).weekday(), 6);
    assert_eq!(day(1970, 1, 1).weekday(), 3);
    assert_eq!(day(2026, 11, 29).label(), "2026-11-29");
    assert!(day(2026, 11, 29) < day(2026, 12, 1));
}

#[test]
fn the_keys_move_the_cursor_and_pick() {
    let mut picker = DatePicker::new(Some(day(2026, 11, 29)), day(2026, 11, 20));

    press(&mut picker, KeyCode::Left);
    press(&mut picker, KeyCode::Up);

    assert_eq!(press(&mut picker, KeyCode::Enter), Picked::Day(day(2026, 11, 21)));

    press(&mut picker, KeyCode::Right);
    press(&mut picker, KeyCode::Down);
    press(&mut picker, KeyCode::PageDown);
    press(&mut picker, KeyCode::Char('<'));

    assert_eq!(press(&mut picker, KeyCode::Enter), Picked::Day(day(2025, 12, 29)));
    assert_eq!(press(&mut picker, KeyCode::PageUp), Picked::Open);
    assert_eq!(press(&mut picker, KeyCode::Char('t')), Picked::Day(day(2026, 11, 20)));
    assert_eq!(press(&mut picker, KeyCode::Backspace), Picked::Any);
    assert_eq!(press(&mut picker, KeyCode::Esc), Picked::Closed);
}

#[test]
fn the_popup_shows_the_month_from_monday_under_its_field() {
    let mut picker = DatePicker::new(None, day(2026, 11, 29));

    let rows = draw(&mut picker);

    // under the field (row 1), from its column
    assert!(rows[2].starts_with("  ┌ from "), "{}", rows[2]);
    assert!(rows[3].contains("‹") && rows[3].contains("November 2026") && rows[3].contains("›"));
    assert!(rows[4].contains("Mo Tu We Th Fr Sa Su"), "{}", rows[4]);

    // November 2026 starts on a Sunday: the week before it shows October's last days
    assert!(rows[5].contains("26 27 28 29 30 31  1"), "{}", rows[5]);
    assert!(rows[10].contains("30  1  2  3  4  5  6"), "{}", rows[10]);
    assert!(
        rows[11].contains("t: today") && rows[11].contains("⌫: any"),
        "{}",
        rows[11]
    );
}

#[test]
fn the_mouse_picks_a_day_steps_the_month_and_closes() {
    let mut picker = DatePicker::new(Some(day(2026, 11, 29)), day(2026, 11, 29));

    assert_eq!(click(&mut picker, "17 18"), Picked::Day(day(2026, 11, 17)));

    // ‹: the month before, the popup stays
    assert_eq!(click(&mut picker, " ‹"), Picked::Open);
    assert!(draw(&mut picker)[3].contains("October 2026"));

    // the wheel: a month per step
    mouse(&mut picker, MouseEventKind::ScrollDown, 5, 5);
    mouse(&mut picker, MouseEventKind::ScrollDown, 5, 5);

    assert!(draw(&mut picker)[3].contains("December 2026"));
    assert_eq!(click(&mut picker, "today"), Picked::Day(day(2026, 11, 29)));
    assert_eq!(click(&mut picker, "any"), Picked::Any);

    // a click beside the popup closes it
    assert_eq!(
        mouse(&mut picker, MouseEventKind::Down(MouseButton::Left), 38, 14),
        Picked::Closed
    );
}
