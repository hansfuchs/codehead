use super::*;

fn ctrl_p(app: &mut App) {
    key(app, KeyCode::Char('p'), KeyModifiers::CONTROL);
}

/// The new-thread form: ctrl+p shows the threads left of its own sidebar, the field keeps its
/// text; the list has the keys, esc gives them back; ctrl+p hides it, the form's sidebar stays.
#[test]
fn ctrl_p_on_the_new_thread_form_toggles_the_threads_not_the_agents() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Title;
    ctrl_p(&mut app);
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

    ctrl_p(&mut app);
    let hidden = drawn(&mut app, 240, 48);

    assert!(!app.thread_list.sidebar.shown(), "{hidden}");
    assert!(app.compose.sidebar.shown(), "{hidden}");
    assert!(app.compose.field == Field::Title);
}

/// The threads tab shows the sidebar over a hidden one; leaving it hides the sidebar again.
/// Shown before: it stays on the next tab.
#[test]
fn the_threads_tab_shows_the_sidebar_and_leaving_it_keeps_the_choice() {
    let mut app = test_app();

    app.thread_list.tlist.set_cards(vec![card("one", |_| {})]);
    app.switch_tab(Tab::Threads);
    let threads = drawn(&mut app, 200, 40);

    assert!(
        app.thread_list.sidebar.shown(),
        "hidden before, shown on the threads tab: {threads}"
    );

    ctrl_p(&mut app);

    assert!(crate::ui::sidebar::hidden(), "ctrl+p on the threads tab: 0 change");

    app.switch_tab(Tab::Agents);
    let agents = drawn(&mut app, 200, 40);

    assert!(!app.thread_list.sidebar.shown(), "hidden again: {agents}");

    ctrl_p(&mut app);
    app.switch_tab(Tab::Threads);
    let _ = drawn(&mut app, 200, 40);

    app.switch_tab(Tab::Merge);
    let merge = drawn(&mut app, 200, 40);

    assert!(app.thread_list.sidebar.shown(), "shown before: it stays: {merge}");
    assert!(merge.contains("thread one"), "{merge}");
}

/// The threads tab right of the sidebar: the chat of the card under the cursor (its last turn).
#[test]
fn the_threads_tab_shows_the_chat_of_the_card_under_the_cursor() {
    use crate::engine::store::{self, Event, Kind};

    let mut app = test_app();
    let thread = store::Thread::new("chat", "task", &std::env::temp_dir(), vec!["ada".into()]);

    thread.save().unwrap();
    let prompt = Kind::Prompt {
        from: "owner".into(),
        to: vec!["ada".into()],
        text: "paint the fence green".into(),
    };

    store::append(&thread.id, &Event::new(None, prompt)).unwrap();
    app.thread_list.tlist.set_cards(vec![card(&thread.id, |_| {})]);
    app.switch_tab(Tab::Threads);
    app.tabs_focus = false;
    let _ = drawn(&mut app, 200, 40);

    // the chat comes off the UI thread
    for _ in 0..200 {
        let read = app.thread_list.detail_reads.poll();

        app.thread_list.tpreview.extend(read);

        if app.thread_list.tpreview.keys().any(|key| key.starts_with("chat:")) {
            break;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    let text = drawn(&mut app, 200, 40);

    assert!(text.contains("paint the fence green"), "{text}");
}
