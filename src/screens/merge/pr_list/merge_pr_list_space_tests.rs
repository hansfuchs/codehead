use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

use super::super::tests::{crew, draw, numbers};
use crate::domain::spaces::{Github, Space};
use crate::ui::{space_filter, theme};

fn space(id: &str, color: &str, owner: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        color: color.into(),
        github: Github {
            owners: vec![owner.into()],
            ..Github::default()
        },
        ..Space::default()
    }
}

/// The crew's PRs with their URLs, `owner` scope on all: acme in work, me in personal, other in
/// 0 space.
fn spaced() -> super::PrList {
    let mut list = crew();

    for entry in &mut list.entries {
        entry.item.url = format!(
            "https://github.com/{}/pull/{}",
            entry.item.pr.repo, entry.item.pr.number
        );
    }

    list.bar.picked.space = super::super::filters::Space::All;
    list.bar.picked.scope = super::super::filters::Scope::All;
    list.space_row.spaces = vec![space("work", "sky", "acme"), space("personal", "mauve", "me")];
    space_filter::set_pick(None);

    list
}

fn press(list: &mut super::PrList, code: KeyCode) {
    list.key(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn the_space_row_sits_over_the_filter_lines_and_up_from_the_1st_line_reaches_it() {
    let mut list = spaced();

    list.focus_rows();
    press(&mut list, KeyCode::Up);

    for _ in 0..10 {
        press(&mut list, KeyCode::Up);
    }

    let rows = draw(&mut list, 100, 24);

    assert!(
        rows[1].starts_with(" space      all 6   ▪ work 4   ▪ personal 1"),
        "{rows:#?}"
    );
    assert!(rows[2].starts_with(" owner       personal "), "{rows:#?}");
    assert!(list.at_top(), "the space row hands ↑ to the host's tabs");

    press(&mut list, KeyCode::Down);

    assert!(!list.at_top());
    assert_eq!(list.bar.line, Some(0));
}

#[test]
fn right_on_the_space_row_keeps_the_prs_of_the_pick_for_the_session() {
    let mut list = spaced();

    list.focus_rows();

    for _ in 0..11 {
        press(&mut list, KeyCode::Up);
    }

    press(&mut list, KeyCode::Right);

    assert_eq!(numbers(&list), vec![5, 4, 3, 2]);
    assert_eq!(space_filter::pick().as_deref(), Some("work"));

    press(&mut list, KeyCode::Right);

    assert_eq!(numbers(&list), vec![1]);
}

#[test]
fn a_pr_in_a_space_has_its_color_bar_in_column_0_outside_the_pill() {
    let mut list = spaced();

    list.focus_rows();
    let backend = ratatui::backend::TestBackend::new(100, 24);
    let mut term = ratatui::Terminal::new(backend).unwrap();

    term.draw(|frame| list.draw(frame, frame.area(), true)).unwrap();
    let buf = term.backend().buffer();
    let rows: Vec<String> = (0..24)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect();
    let top = rows.iter().position(|row| row.contains("pr 6")).unwrap() as u16;
    let work = rows.iter().position(|row| row.contains("pr 5")).unwrap() as u16;

    // pr 6 (other/lib, 0 space): the pill's blank; pr 5 (acme): the bar in sky, off the pill
    assert_eq!(buf[(0, top)].symbol(), " ");
    assert_eq!(buf[(0, work)].symbol(), "▌");
    assert_eq!(buf[(0, work)].fg, space_filter::color("sky"));
    assert_ne!(buf[(0, work)].bg, theme::pill().bg.unwrap_or_default());
}

#[test]
fn zero_spaces_draw_no_space_row_and_up_from_the_1st_line_leaves_the_list() {
    let mut list = spaced();

    list.space_row.spaces.clear();
    list.focus_rows();

    for _ in 0..11 {
        press(&mut list, KeyCode::Up);
    }

    let rows = draw(&mut list, 100, 24);

    assert!(rows[1].starts_with(" owner "), "{rows:#?}");
    assert!(list.at_top());
    assert_eq!(numbers(&list).len(), 6);
}

/// The dump's PR list: the keys on the space row, the owner row under it.
pub(crate) fn pr_list_on_space_row(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut list = spaced();

    list.focus_rows();

    for _ in 0..11 {
        press(&mut list, KeyCode::Up);
    }

    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height)).unwrap();

    term.draw(|frame| list.draw(frame, frame.area(), true)).unwrap();

    term.backend().buffer().clone()
}

#[test]
fn a_click_on_a_space_picks_it_and_a_click_on_a_pr_takes_the_keys_back() {
    let mut list = spaced();

    let click = |list: &mut super::PrList, column: u16, row: u16| {
        list.mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };

    let rows = draw(&mut list, 100, 24);
    let x = rows[1].split("work").next().unwrap().chars().count() as u16;

    click(&mut list, x, 1);

    assert_eq!(numbers(&list), vec![5, 4, 3, 2]);
    assert!(list.space_row.focus);

    draw(&mut list, 100, 24);
    let (area, _) = list.rows[1];

    click(&mut list, area.x, area.y);

    assert!(!list.space_row.focus);
    assert_eq!(list.cursor, 1);
}
