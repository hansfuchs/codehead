use ratatui::layout::Rect;

use super::pick_area;

#[test]
fn the_commit_dropdown_opens_under_its_picker_row_at_the_panels_left_edge() {
    let screen = Rect::new(0, 0, 200, 50);

    // the panel at the screen's left edge (a thread's changes view)
    assert_eq!(
        pick_area(Rect::new(0, 3, 36, 40), 20, screen),
        Some(Rect::new(0, 4, 50, 12))
    );

    // the merge tab: the panel right of the PR list
    assert_eq!(
        pick_area(Rect::new(61, 6, 36, 40), 5, screen),
        Some(Rect::new(61, 7, 50, 7))
    );

    // 0 room right of the panel: shifted left, never over the screen's edge
    assert_eq!(
        pick_area(Rect::new(170, 6, 30, 40), 5, screen),
        Some(Rect::new(150, 7, 50, 7))
    );

    // a screen under 50 columns: the screen's width
    assert_eq!(
        pick_area(Rect::new(0, 2, 36, 20), 3, Rect::new(0, 0, 40, 24)),
        Some(Rect::new(0, 3, 40, 5))
    );
}
