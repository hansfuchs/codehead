use super::*;

/// The accent areas of APP drawn at WIDTH x HEIGHT (the 1-cursor rule: max. 1).
fn cursor_areas(app: &mut App, width: u16, height: u16) -> Vec<ratatui::layout::Rect> {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal.draw(|frame| app.draw(frame)).unwrap();
    crate::ui::theme::cursor_areas(terminal.backend().buffer())
}

/// Every tab of the start screen, with the keys on the tab row and on the tab's content: max.
/// 1 area on the accent bg, the 1 place the keys act.
#[test]
fn every_tab_has_max_1_cursor() {
    crate::engine::flows::fixtures::install();

    for tab in [
        Tab::New,
        Tab::Threads,
        Tab::Projects,
        Tab::Merge,
        Tab::Agents,
        Tab::Settings,
    ] {
        for tabs_focus in [true, false] {
            let mut app = test_app();

            app.switch_tab(tab);
            app.tabs_focus = tabs_focus;

            // a picked agent: its card on its color (the accent by default), 0 cursor
            app.compose.picks.clear();
            let areas = cursor_areas(&mut app, 200, 50);

            assert!(
                areas.len() <= 1,
                "{tab:?} tabs_focus={tabs_focus}: {areas:?}\n{}",
                dump(&mut app, 200, 50)
            );
        }
    }
}
