use super::*;

fn alt_t(app: &mut App) {
    key(app, KeyCode::Char('t'), KeyModifiers::ALT);
}

/// The new-thread form, the sidebar hidden: alt+t shows the threads left of its own sidebar with
/// the keys; esc: back to the field, the threads stay; alt+t: they go, the form's sidebar stays.
#[test]
fn alt_t_on_the_new_thread_form_shows_and_hides_the_threads() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Title;
    alt_t(&mut app);
    let shown = drawn(&mut app, 240, 48);

    assert!(app.thread_list.sidebar.shown(), "{shown}");
    assert!(
        app.compose.sidebar.shown(),
        "the form's sidebar right of the threads: {shown}"
    );
    assert!(shown.contains("thread one"), "{shown}");
    assert_eq!(app.compose.field, Field::Title, "the form's field stays");
    assert!(app.thread_list.sidebar.keys);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!app.thread_list.sidebar.keys, "esc: the keys back on the form");

    let stays = drawn(&mut app, 240, 48);

    assert!(app.thread_list.sidebar.shown(), "{stays}");

    alt_t(&mut app);
    let hidden = drawn(&mut app, 240, 48);

    assert!(!app.thread_list.sidebar.shown(), "{hidden}");
    assert!(app.compose.sidebar.shown(), "{hidden}");
    assert_eq!(app.compose.field, Field::Title);
}

/// Out of a thread as in one: the threads sidebar from row 0, the main tabs right of it.
#[test]
fn the_sidebar_takes_the_full_height_and_the_header_sits_right_of_it() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.focus_threads_sidebar();
    let text = drawn(&mut app, 200, 40);
    let top = text.lines().next().unwrap_or_default();

    assert!(top.trim_start().starts_with("threads"), "{text}");
    assert!(top.contains("code") && top.contains("settings"), "{text}");
    assert!(text.contains("thread one"), "{text}");
    assert!(app.thread_list.sidebar.keys && !app.tabs_focus);
}

/// 0 hint is cut mid-word, and the list's footer names the place esc goes back to.
#[test]
fn the_footer_ends_at_a_whole_hint_and_names_the_way_back() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    let narrow = drawn(&mut app, 80, 40);
    let footer = narrow.trim_end().lines().last().unwrap_or_default();

    assert!(
        footer.contains(crate::ui::keys::SEND_KEY) && !footer.contains("ctrl+v"),
        "{footer}"
    );
    assert!(footer.contains("  alt+t: threads · alt+m: quick"), "{footer}");

    drawn(&mut app, 200, 40);
    alt_t(&mut app);
    let list = drawn(&mut app, 200, 40);

    assert!(list.contains("esc: new thread · alt+t: hide"), "{list}");
}

/// A window with 0 room for both: the threads take it whole while they have the keys.
#[test]
fn a_narrow_window_shows_the_threads_in_the_contents_place_until_esc() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Title;
    drawn(&mut app, 200, 40);
    alt_t(&mut app);

    assert!(app.sidebar_keys());

    let shrunk = drawn(&mut app, 80, 40);

    assert!(shrunk.contains("one") && !shrunk.contains("new thread  "), "{shrunk}");
    assert!(shrunk.contains("alt+t: hide"), "{shrunk}");

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    let form = drawn(&mut app, 80, 40);

    assert!(!app.sidebar_keys() && app.compose.field == Field::Title, "{form}");

    alt_t(&mut app);
    drawn(&mut app, 80, 40);

    assert!(app.sidebar_keys() && app.thread_list.sidebar.covers());

    alt_t(&mut app);
    drawn(&mut app, 80, 40);

    assert!(!app.sidebar_keys() && !crate::ui::sidebar::hidden());
}

/// The settings get the whole width; alt+t still shows the threads while they have the keys.
#[test]
fn the_settings_hide_the_threads_until_their_key() {
    let mut app = test_app();

    app.tab = Tab::Settings;
    drawn(&mut app, 170, 40);

    assert!(!app.thread_list.sidebar.shown());

    alt_t(&mut app);
    drawn(&mut app, 170, 40);

    assert!(app.thread_list.sidebar.shown());

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    drawn(&mut app, 170, 40);

    assert!(!app.thread_list.sidebar.shown());
}

fn press(app: &mut App, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

/// A click in the threads filter: its cursor.
#[test]
fn a_click_in_the_threads_filter_sets_its_cursor() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.focus_threads_sidebar();
    drawn(&mut app, 200, 40);
    let empty = app.thread_list.tlist.filter.area();

    press(&mut app, empty.x + 4, empty.y);
    type_text(&mut app, "thrd");
    drawn(&mut app, 200, 40);

    assert_eq!(app.thread_list.tlist.filter.text(), "thrd");

    let area = app.thread_list.tlist.filter.area();

    press(&mut app, area.x + 3, area.y);

    assert_eq!(app.thread_list.tlist.filter.cursor(), (0, 3));
}

/// A paste filters the list, but not behind the actions dropdown.
#[test]
fn a_paste_behind_the_actions_dropdown_leaves_the_filter() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.focus_threads_sidebar();
    key(&mut app, KeyCode::Char('.'), KeyModifiers::CONTROL);
    app.paste("on");

    assert_eq!(app.thread_list.tlist.filter.text(), "");

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);
    app.paste("on");

    assert_eq!(app.thread_list.tlist.filter.text(), "on");
}

/// The actions dropdown sits right of the sidebar: a click on its row runs it.
#[test]
fn a_click_on_the_actions_dropdown_runs_its_row() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.focus_threads_sidebar();
    drawn(&mut app, 200, 40);
    key(&mut app, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let text = drawn(&mut app, 200, 40);
    let sidebar = app.thread_list.sidebar.rect.right();
    let column_of = |line: &str| line.find(" delete").map(|at| line[..at].chars().count() as u16 + 1);
    let (row, column) = text
        .lines()
        .enumerate()
        .take(30)
        .find_map(|(row, line)| Some((row, column_of(line)?)))
        .expect("the delete row");

    assert!(column > sidebar, "{text}");

    press(&mut app, column, row as u16);
    let asked = drawn(&mut app, 200, 40);

    assert!(
        app.thread_list.tlist.modal() && !asked.contains("┌ actions "),
        "{asked}"
    );
}

/// The notes' and the agents' filter row: a click gives it the keys.
#[test]
fn a_click_on_the_agents_filter_gives_it_the_keys() {
    let mut app = test_app();

    app.switch_tab(Tab::Agents);
    drawn(&mut app, 200, 40);
    let area = app.agent_list.afilter_ta.area();

    press(&mut app, area.x + 2, area.y);
    type_text(&mut app, "am");

    assert_eq!(app.agent_list.afilter.as_deref(), Some("am"));
}

/// alt+n with a half-typed task: the thread that asks opens, the text stays as a draft.
#[test]
fn alt_n_on_the_new_thread_form_opens_the_thread_that_waits() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![
        card("one", |_| {}),
        card("two", |card| card.agents.blocked = true),
    ]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
    type_text(&mut app, "half a task");
    key(&mut app, KeyCode::Char('n'), KeyModifiers::ALT);

    assert!(
        matches!(&app.outcome, Some(Outcome::Resume(worktree)) if worktree.thread.as_ref().is_some_and(|thread| thread.id == "two")),
        "the thread that asks"
    );

    let drafts = crate::domain::drafts::load(&app.cfg.drafts, "");

    assert!(drafts.iter().any(|draft| draft.prompt == "half a task"), "{drafts:?}");
}
