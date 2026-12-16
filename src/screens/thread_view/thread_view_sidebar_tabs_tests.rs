use super::sidebar_tests::{screen, view};
use super::*;

#[test]
fn the_wide_merge_view_has_the_sidebar_left_and_the_chat_right() {
    let mut view = view("sidebartest-0000");

    view.set_pane(Pane::Merge);
    let rows = screen(&mut view, 240, 40);

    // the sidebar on every tab: 60 columns on 240, the view bar right of it
    assert!(view.sidebar.shown());
    assert!(rows[0].starts_with(" threads"), "{}", rows[0]);
    assert!(rows[0].find("code").is_some_and(|at| at > 60), "{}", rows[0]);

    // right of the sidebar: 179 columns, the merge view 3/5, the chat the rest
    assert!(view.layout.wide_split);
    assert_eq!(view.layout.view_rect.x, 61);
    assert!(view.layout.view_rect.right() <= 168, "{:?}", view.layout.view_rect);
    assert_eq!(view.layout.stream_rect.x, 169);

    // a screen < SPLIT_MIN: the merge view alone, right of the sidebar
    screen(&mut view, 150, 40);

    assert!(view.sidebar.shown() && !view.layout.wide_split);
    assert_eq!(view.layout.view_rect.x, 49);
}

#[test]
fn the_files_list_is_as_wide_as_the_sidebar() {
    let mut view = view("sidebartest-0000");

    screen(&mut view, 200, 40);
    let sidebar = view.layout.stream_rect.x - 1;

    view.set_pane(Pane::Files);
    screen(&mut view, 200, 40);

    assert_eq!(sidebar, crate::ui::sidebar::width(200));
    assert_eq!(
        view.layout.view_rect.x,
        sidebar + 1,
        "the files view right of the sidebar"
    );
}
