use super::super::start_screen_tests::{buffer, card, drawn, key, test_app};
use super::super::{App, Tab};
use crate::domain::agents::Agent;
use crate::domain::spaces::Space;
use crate::infra::background::Reads;
use crate::ui::space_filter;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

fn space(id: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        ..Space::default()
    }
}

fn agent(name: &str, space: Option<&str>) -> Agent {
    Agent {
        name: name.into(),
        harness: "claude".into(),
        space: space.map(str::to_string),
        // the badge shows on every host: the host's sandbox probe never changes the rows
        unsandboxed: true,
        ..Default::default()
    }
}

/// The agents tab: amon (0 space), wally (work); spaces work + personal; the keys on amon.
fn agents_tab() -> App {
    let mut app = test_app();

    app.task_space.spaces = vec![space("work"), space("personal")];
    app.agent_list.agents = vec![agent("amon", None), agent("wally", Some("work"))];
    app.switch_tab(Tab::Agents);
    app.agent_list.agent_reads = Reads::default();
    app.tabs_focus = false;
    space_filter::set_pick(None);

    app
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

fn click(app: &mut App, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

/// A paste on the space row filters and gives the cards the keys, as a typed letter does.
#[test]
fn a_paste_on_the_space_row_goes_to_the_filter_with_the_keys() {
    let mut app = agents_tab();

    app.agent_list.space_focus = true;
    app.paste("wal");

    assert_eq!(app.agent_list.afilter.as_deref(), Some("wal"));
    assert!(app.agent_cards_keys());
}

#[test]
fn the_agents_tab_shows_the_space_row_and_up_from_the_1st_card_reaches_it() {
    let mut app = agents_tab();

    let rows = drawn(&mut app, 140, 40);

    assert!(
        rows.contains("space      all 2   work 1   personal 0   any space 1"),
        "{rows}"
    );

    press(&mut app, KeyCode::Up);

    assert!(app.agent_list.space_focus && !app.tabs_focus);

    press(&mut app, KeyCode::Up);

    assert!(!app.agent_list.space_focus && app.tabs_focus);
}

#[test]
fn right_on_the_space_row_keeps_the_agents_of_the_pick() {
    let mut app = agents_tab();

    drawn(&mut app, 140, 40);
    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Right);
    let work = drawn(&mut app, 140, 40);

    press(&mut app, KeyCode::Left);
    press(&mut app, KeyCode::Left);
    let any = drawn(&mut app, 140, 40);

    assert_eq!(space_filter::pick().as_deref(), Some(space_filter::ANY));
    assert!(work.contains("wally") && !work.contains("amon"), "{work}");
    assert!(any.contains("amon") && !any.contains("wally"), "{any}");
}

#[test]
fn zero_spaces_draw_no_space_row_on_the_agents_tab() {
    let mut app = agents_tab();

    app.task_space.spaces.clear();
    let rows = drawn(&mut app, 140, 40);

    press(&mut app, KeyCode::Up);

    assert!(!rows.contains("any space"), "{rows}");
    assert!(app.tabs_focus);
}

#[test]
fn the_threads_sidebar_on_its_space_row_shows_the_rows_keys_in_the_footer() {
    let mut app = test_app();

    app.focus_threads_sidebar();
    app.thread_list.tlist.spaces = vec![space("work"), space("personal")];
    app.thread_list.tlist.focus = crate::features::thread_list::Focus::Space;
    app.tabs_focus = false;
    let rows = drawn(&mut app, 140, 40);
    let footer = rows.lines().last().unwrap_or_default();

    assert!(footer.contains("←→: space") && footer.contains("↑: show"), "{footer}");
    assert!(!footer.contains("ctrl+f"), "{footer}");
}

/// The dump's threads sidebar: cards of work, personal, 0 space; the keys on the space row.
pub(crate) fn threads_on_space_row(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut app = test_app();

    app.focus_threads_sidebar();
    app.thread_list.tlist.spaces = vec![space("work"), space("personal")];
    app.thread_list.tlist.set_cards(vec![
        card("t1", |card| card.space = Some("work".into())),
        card("t2", |card| card.space = Some("personal".into())),
        card("t3", |_| ()),
    ]);
    app.thread_list.tlist.focus = crate::features::thread_list::Focus::Space;
    app.tabs_focus = false;
    space_filter::set_pick(None);

    buffer(&mut app, width, height)
}

/// The dump's agents tab: the keys on the space row, `any space` picked.
pub(crate) fn agents_on_any_space(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut app = agents_tab();

    press(&mut app, KeyCode::Up);
    press(&mut app, KeyCode::Left);

    buffer(&mut app, width, height)
}

/// The dump's agents tab: the cursor on wally's card, an agent of work.
pub(crate) fn agents_on_space_card(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut app = agents_tab();

    app.agent_list.acursor = 1;

    buffer(&mut app, width, height)
}

#[test]
fn a_click_on_a_space_keeps_its_agents_and_a_click_on_a_card_takes_the_keys_back() {
    let mut app = agents_tab();
    let rows = drawn(&mut app, 140, 40);
    let (y, row) = rows
        .lines()
        .enumerate()
        .find(|(_, row)| row.contains("work 1"))
        .unwrap();
    let x = row.split("work").next().unwrap().chars().count() as u16;

    click(&mut app, x, y as u16);
    let work = drawn(&mut app, 140, 40);

    assert!(work.contains("wally") && !work.contains("amon"), "{work}");
    assert!(app.agent_list.space_focus);

    let (card, _) = app.agent_list.acards[0];

    click(&mut app, card.x + 2, card.y + 1);

    assert!(!app.agent_list.space_focus);
}
