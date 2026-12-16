use super::*;

fn alt_t(app: &mut App) {
    key(app, KeyCode::Char('t'), KeyModifiers::ALT);
}

/// The new-thread form, the sidebar hidden: alt+t shows the threads left of its own sidebar while
/// they have the keys; esc and alt+t go back to the field, the form's sidebar stays.
#[test]
fn alt_t_on_the_new_thread_form_goes_to_the_threads_and_back() {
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
    assert!(app.compose.field == Field::Title, "the form's field stays");
    assert!(app.thread_list.sidebar.keys);

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(!app.thread_list.sidebar.keys, "esc: the keys back on the form");

    alt_t(&mut app);
    let focused = drawn(&mut app, 240, 48);

    assert!(app.thread_list.sidebar.shown(), "{focused}");
    assert!(app.thread_list.sidebar.keys);

    alt_t(&mut app);
    let hidden = drawn(&mut app, 240, 48);

    assert!(!app.thread_list.sidebar.shown(), "{hidden}");
    assert!(app.compose.sidebar.shown(), "{hidden}");
    assert!(app.compose.field == Field::Title);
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
    assert!(footer.contains("  alt+t threads  alt+m quick"), "{footer}");

    drawn(&mut app, 200, 40);
    alt_t(&mut app);
    let list = drawn(&mut app, 200, 40);

    assert!(list.contains("esc / alt+t: new thread"), "{list}");
}

/// The window shrinks while the threads have the keys: back to the form's field, and why.
#[test]
fn a_shrunk_window_gives_the_threads_keys_back() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Title;
    drawn(&mut app, 200, 40);
    alt_t(&mut app);

    assert!(app.sidebar_keys());

    let shrunk = drawn(&mut app, 80, 40);

    assert!(!app.sidebar_keys() && app.compose.field == Field::Title, "{shrunk}");
    assert!(shrunk.contains("the threads need 109 columns"), "{shrunk}");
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
