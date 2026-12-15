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

/// A step to review: the status line says so, the step note adds 0 tag. Another note still tags.
#[test]
fn a_step_to_review_shows_once_on_its_card() {
    use crate::domain::notifications::{Kind, Note};

    let note = |kind: Kind| Note {
        thread: "one".into(),
        title: "one title".into(),
        dir: std::path::PathBuf::new(),
        kind,
        agents: Vec::new(),
        ts: 1,
        text: String::new(),
        comment: String::new(),
    };
    let mut review = card("one");

    review.completion.review = true;
    let place = crate::features::thread_list::chains::Place::Head { count: 1, open: false };

    let tags = |notes: &[Note]| {
        super::card_tags(&review, place, notes)
            .iter()
            .map(|span| span.content.to_string())
            .collect::<String>()
    };

    assert_eq!(tags(&[note(Kind::Step)]), "");
    assert!(
        tags(&[note(Kind::Ask)]).contains("question"),
        "{}",
        tags(&[note(Kind::Ask)])
    );
}

/// More threads than rows, the last status tab picked: the count of hidden threads right of the
/// tabs, never over them (`all 20` stays whole).
#[test]
fn the_hidden_count_leaves_the_status_tabs_whole() {
    let cards = (0..20).map(|i| card(&format!("t{i}"))).collect();
    let mut list = ThreadList::new(Mode::Switch, None, None, cards);

    list.stat_pick = Some(crate::features::thread_list::StatusTab::All);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(54, 20)).unwrap();

    terminal.draw(|frame| list.draw(frame, frame.area(), 0)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = |y: u16| (0..54).map(|x| buffer[(x, y)].symbol().to_string()).collect::<String>();
    let status = (0..20).map(row).find(|text| text.contains("status")).unwrap();

    assert!(status.contains("all 20") && status.contains("0↑ · "), "{status:?}");
}
