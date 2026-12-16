use crate::domain::spaces::Space;
use crate::features::thread_list::{Focus, Mode, ThreadList};
use crate::ui::thread_card::Card;
use crate::ui::{space_filter, theme};
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn card(id: &str, space: Option<&str>) -> Card {
    Card {
        id: id.into(),
        title: format!("{id} title"),
        state: "open".into(),
        space: space.map(str::to_string),
        ..Default::default()
    }
}

fn space(id: &str, color: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        color: color.into(),
        ..Space::default()
    }
}

/// 3 threads: 2 in work, 1 in 0 space; spaces work + personal.
fn spaced_list() -> ThreadList {
    let cards = vec![
        card("alpha", Some("work")),
        card("beta", None),
        card("gamma", Some("work")),
    ];
    let mut list = ThreadList::new(Mode::Switch, None, None, cards);

    list.spaces = vec![space("work", "sky"), space("personal", "mauve")];
    list.focus = Focus::List;
    space_filter::set_pick(None);

    list
}

fn draw(list: &mut ThreadList) -> ratatui::buffer::Buffer {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(70, 24)).unwrap();

    terminal.draw(|frame| list.draw(frame, frame.area(), 0)).unwrap();

    terminal.backend().buffer().clone()
}

fn rows(buffer: &ratatui::buffer::Buffer) -> Vec<String> {
    (0..buffer.area.height)
        .map(|y| (0..buffer.area.width).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}

fn press(list: &mut ThreadList, code: KeyCode) {
    list.key(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn the_space_row_sits_above_the_status_tabs_and_up_walks_the_rows() {
    let mut list = spaced_list();

    let drawn = rows(&draw(&mut list));

    assert!(
        drawn[2].contains("space      all 3   ▪ work 2   ▪ personal 0"),
        "{drawn:#?}"
    );
    assert!(drawn[3].contains("status"), "{drawn:#?}");
    assert_eq!(
        drawn[2].find(" all"),
        drawn[3].find(" open"),
        "1 pill column: {drawn:#?}"
    );

    press(&mut list, KeyCode::Up);

    assert_eq!(list.focus, Focus::Status);

    press(&mut list, KeyCode::Up);

    assert_eq!(list.focus, Focus::Space);

    press(&mut list, KeyCode::Up);

    assert_eq!(list.focus, Focus::Views);

    press(&mut list, KeyCode::Down);

    assert_eq!(list.focus, Focus::Space);
}

#[test]
fn right_on_the_space_row_filters_the_cards_and_sticks_for_the_session() {
    let mut list = spaced_list();

    list.focus = Focus::Space;
    press(&mut list, KeyCode::Right);
    let drawn = rows(&draw(&mut list)).join("\n");

    assert!(
        drawn.contains("alpha title") && drawn.contains("gamma title"),
        "{drawn}"
    );
    assert!(!drawn.contains("beta title"), "{drawn}");
    assert_eq!(space_filter::pick().as_deref(), Some("work"));

    let mut other = spaced_list_keeping_pick();
    let other_drawn = rows(&draw(&mut other)).join("\n");

    assert!(
        !other_drawn.contains("beta title"),
        "the pick is the session's: {other_drawn}"
    );
}

fn spaced_list_keeping_pick() -> ThreadList {
    let pick = space_filter::pick();
    let list = spaced_list();

    space_filter::set_pick(pick);
    list
}

#[test]
fn a_card_in_a_space_has_its_color_bar_in_column_0_outside_the_pill() {
    let mut list = spaced_list();

    let buffer = draw(&mut list);
    let drawn = rows(&buffer);
    let alpha = drawn.iter().position(|row| row.contains("alpha title")).unwrap();
    let beta = drawn.iter().position(|row| row.contains("beta title")).unwrap();

    assert_eq!(buffer[(0, alpha as u16)].symbol(), "▌", "{drawn:#?}");
    assert_eq!(buffer[(0, alpha as u16)].fg, theme::pal().sky);
    assert_ne!(
        buffer[(0, alpha as u16)].bg,
        theme::pal().accent,
        "the bar is outside the cursor's pill"
    );
    assert_eq!(
        buffer[(0, alpha as u16)].bg,
        buffer[(0, alpha as u16 - 1)].bg,
        "the bar keeps the bg under the card"
    );
    assert_ne!(buffer[(0, beta as u16)].symbol(), "▌", "0 space: 0 bar");
}

#[test]
fn zero_spaces_draw_no_space_row() {
    let mut list = spaced_list();

    list.spaces.clear();
    let drawn = rows(&draw(&mut list));

    assert!(drawn.iter().all(|row| !row.contains("space ")), "{drawn:#?}");
    assert!(drawn[2].contains("status"), "{drawn:#?}");
}

#[test]
fn a_click_on_a_space_picks_it() {
    let mut list = spaced_list();
    let drawn = rows(&draw(&mut list));
    let x = drawn[2].split("work").next().unwrap().chars().count() as u16;

    list.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: 2,
        modifiers: KeyModifiers::NONE,
    });

    assert_eq!(space_filter::pick().as_deref(), Some("work"));
    assert_eq!(list.focus, Focus::Space);
}
