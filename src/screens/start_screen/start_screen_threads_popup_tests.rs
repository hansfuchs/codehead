use super::*;

fn alt_t(app: &mut App) {
    key(app, KeyCode::Char('t'), KeyModifiers::ALT);
}

/// alt+t over the new-thread form: the threads in a box, ctrl+f: its filter; esc, alt+t: back
/// to the field.
#[test]
fn alt_t_on_the_new_thread_form_opens_and_closes_the_threads() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Title;
    let before = drawn(&mut app, 200, 48);

    assert!(!before.contains("thread one"), "{before}");

    for close in [
        (KeyCode::Esc, KeyModifiers::NONE),
        (KeyCode::Char('t'), KeyModifiers::ALT),
    ] {
        alt_t(&mut app);
        let shown = drawn(&mut app, 200, 48);

        assert!(shown.contains("┌ threads") && shown.contains("thread one"), "{shown}");

        key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
        type_text(&mut app, "on");

        assert_eq!(app.thread_list.tlist.filter.text(), "on");

        key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
        app.thread_list.tlist.filter.set_text("");
        key(&mut app, close.0, close.1);

        assert!(!drawn(&mut app, 200, 48).contains("thread one"));
        assert!(app.compose.field == Field::Title && app.compose.title.is_empty());
    }
}

/// No tab has a list left of it: the main tabs start at the 1st column, under the open box too.
#[test]
fn the_view_keeps_its_width_under_the_open_box() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);

    for tab in [Tab::Code, Tab::Merge, Tab::Settings, Tab::Notes] {
        app.switch_tab(tab);
        let closed = drawn(&mut app, 170, 40);

        alt_t(&mut app);
        let open = drawn(&mut app, 170, 40);

        assert!(!closed.contains("thread one") && open.contains("thread one"), "{open}");
        assert_eq!(closed.lines().next(), open.lines().next());
    }
}

/// 0 hint is cut mid-word; the open box: the keys of its row in focus.
#[test]
fn the_footer_ends_at_a_whole_hint_and_has_the_keys_of_the_open_box() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    let last = |text: &str| text.trim_end().lines().last().unwrap_or_default().to_string();
    let footer = last(&drawn(&mut app, 80, 40));

    assert!(
        footer.contains(crate::ui::keys::SEND_KEY) && !footer.contains("ctrl+v"),
        "{footer}"
    );
    assert!(footer.contains("  alt+t: threads · alt+m: quick"), "{footer}");

    alt_t(&mut app);
    let open = last(&drawn(&mut app, 80, 40));

    assert!(open.contains("a: archive") && !open.contains("start"), "{open}");

    key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
    let filtering = last(&drawn(&mut app, 80, 40));

    assert!(
        filtering.contains("type: filter") && !filtering.contains("archive"),
        "{filtering}"
    );
}

/// The quick key switches: the box goes, the quick modal opens at once.
#[test]
fn the_quick_key_switches_from_the_threads_to_the_quick_modal() {
    for (code, modifiers) in [('m', KeyModifiers::ALT), ('i', KeyModifiers::CONTROL)] {
        let mut app = test_app();

        app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
        alt_t(&mut app);
        key(&mut app, KeyCode::Char(code), modifiers);

        assert!(app.overlays.menu.is_some() && !app.threads_popup_open());

        alt_t(&mut app);

        assert!(app.overlays.menu.is_none() && app.threads_popup_open());
    }
}

/// A main tab's key and a click beside the box close it; the tab's key shows its tab too.
#[test]
fn a_main_tab_and_a_click_beside_the_box_close_it() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    alt_t(&mut app);
    key(&mut app, KeyCode::F(4), KeyModifiers::NONE);

    assert!(!app.threads_popup_open() && app.cur_tab() == Tab::Settings);

    alt_t(&mut app);
    drawn(&mut app, 170, 40);
    press(&mut app, 2, 10);

    assert!(!app.threads_popup_open() && app.cur_tab() == Tab::Settings);
}

/// The settings take pasted text, not behind the open box: its filter does.
#[test]
fn a_paste_over_the_settings_goes_to_the_box() {
    let mut app = test_app();

    app.switch_tab(Tab::Settings);
    alt_t(&mut app);
    key(&mut app, KeyCode::Char('f'), KeyModifiers::CONTROL);
    app.paste("on");

    assert_eq!(app.thread_list.tlist.filter.text(), "on");
}

/// The view `claude`: a click picks the row it is on, the 1st too.
#[test]
fn a_click_on_a_row_of_the_claude_view_picks_that_row() {
    let mut app = test_app();

    app.thread_list.worktrees = Some(Vec::new());
    app.thread_list.sessions = ["session a", "session b", "session c"]
        .map(|title| Session {
            id: title.into(),
            title: title.into(),
            cwd: "/x".into(),
            ..Default::default()
        })
        .into();
    alt_t(&mut app);
    app.thread_list.tlist.view = crate::features::thread_list::View::Claude;
    let text = drawn(&mut app, 120, 40);
    let row_of = |title: &str| text.lines().position(|line| line.contains(title)).expect("the row") as u16;
    let column = app.thread_list.tlist.list.x + 2;

    for (i, title) in ["session b", "session a", "session c"].into_iter().enumerate() {
        press(&mut app, column, row_of(title));

        assert_eq!(app.thread_list.tcursor, [1, 0, 2][i], "{text}");
    }
}

fn press(app: &mut App, column: u16, row: u16) {
    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row,
        modifiers: KeyModifiers::NONE,
    });
}

/// A click in the threads filter: its keys and its cursor; a click on a card gives them back.
#[test]
fn a_click_in_the_threads_filter_sets_its_cursor() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.open_threads_popup();
    drawn(&mut app, 200, 40);
    let empty = app.thread_list.tlist.filter.area();

    press(&mut app, empty.x + 4, empty.y);
    type_text(&mut app, "thrd");
    drawn(&mut app, 200, 40);

    assert_eq!(app.thread_list.tlist.filter.text(), "thrd");

    let area = app.thread_list.tlist.filter.area();

    press(&mut app, area.x + 3, area.y);

    assert!(app.thread_list.tlist.filtering);
    assert_eq!(app.thread_list.tlist.filter.cursor(), (0, 3));

    let list = app.thread_list.tlist.list;

    press(&mut app, list.x + 2, list.y + 2);

    assert!(!app.thread_list.tlist.filtering);
}

/// A paste filters the list only while the filter has the keys, never behind the dropdown.
#[test]
fn a_paste_behind_the_actions_dropdown_leaves_the_filter() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.open_threads_popup();
    key(&mut app, KeyCode::Char('.'), KeyModifiers::CONTROL);
    app.paste("on");

    assert_eq!(app.thread_list.tlist.filter.text(), "");
}

/// The actions dropdown: a click on its row runs it.
#[test]
fn a_click_on_the_actions_dropdown_runs_its_row() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.open_threads_popup();
    drawn(&mut app, 200, 40);
    key(&mut app, KeyCode::Char('.'), KeyModifiers::CONTROL);
    let text = drawn(&mut app, 200, 40);
    let column_of = |line: &str| line.find(" delete").map(|at| line[..at].chars().count() as u16 + 1);
    let (row, column) = text
        .lines()
        .enumerate()
        .take(30)
        .find_map(|(row, line)| Some((row, column_of(line)?)))
        .expect("the delete row");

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

    assert!(app.agent_list.afilter_editing);
    assert_eq!(app.agent_list.afilter.as_deref(), Some("am"));
}
