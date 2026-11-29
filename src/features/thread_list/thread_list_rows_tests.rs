use crate::features::thread_list::{Focus, Mode, ThreadList};
use crate::ui::theme;
use crate::ui::thread_card::Card;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

fn card(id: &str) -> Card {
    Card {
        id: id.into(),
        title: format!("{id} title"),
        state: "open".into(),
        ..Default::default()
    }
}

fn draw(list: &mut ThreadList) -> ratatui::buffer::Buffer {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(60, 20)).unwrap();

    terminal.draw(|frame| list.draw(frame, frame.area(), 0)).unwrap();

    terminal.backend().buffer().clone()
}

/// The threads as rows: 1 empty row between 2 threads, 0 rule, 0 border. The cursor's row: an
/// accent bar at its left.
#[test]
fn threads_are_rows_with_an_empty_row_between() {
    let mut list = ThreadList::new(Mode::Switch, None, None, vec![card("one"), card("two")]);

    list.focus = Focus::List;
    let buffer = draw(&mut list);
    let row = |y: u16| (0..60).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>();
    let one = (0..20).find(|&y| row(y).contains("one title")).unwrap();

    assert!(
        row(one + 3).contains("two title"),
        "{:#?}",
        (0..20).map(row).collect::<Vec<_>>()
    );
    assert!(row(one - 1).trim().is_empty() && row(one + 2).trim().is_empty());
    assert!(!(0..20).any(|y| ["│", "┌", "──"].iter().any(|line| row(y).contains(line))));

    let bar = |y: u16| buffer[(0, y)].bg == theme::pal().accent;

    assert!(bar(one) && bar(one + 1) && !bar(one + 3), "cursor on the 1st row");

    list.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    let buffer = draw(&mut list);
    let bar = |y: u16| buffer[(0, y)].bg == theme::pal().accent;

    assert!(!bar(one) && bar(one + 3) && bar(one + 4), "cursor on the last row");
}
