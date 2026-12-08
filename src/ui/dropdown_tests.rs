use super::*;

#[test]
fn window_follows_the_cursor() {
    assert_eq!(fit(0, 0, 5, 10), 0);
    assert_eq!(fit(0, 12, 30, 10), 3);
    assert_eq!(fit(3, 12, 30, 10), 3);
    assert_eq!(fit(3, 2, 30, 10), 2);
    assert_eq!(fit(25, 29, 30, 10), 20);
    assert_eq!(fit(0, 29, 30, 10), 20);
}

#[test]
fn placed_where_room_is() {
    let area = Rect::new(0, 0, 80, 30);
    let cell = |x, y| Rect::new(x, y, 1, 1);

    // room above: above, bottom on the row over the anchor
    assert_eq!(place(cell(5, 20), 20, 4, area, true), Some(Rect::new(5, 14, 20, 6)));

    // 0 room above: below
    assert_eq!(place(cell(5, 1), 20, 4, area, true), Some(Rect::new(5, 2, 20, 6)));

    // 30 rows: 10 in view
    assert_eq!(place(cell(5, 20), 20, 30, area, true).map(|rect| rect.height), Some(12));

    // less room than rows on both sides: the bigger side, cut
    assert_eq!(
        place(cell(5, 8), 20, 30, Rect::new(0, 0, 80, 14), true),
        Some(Rect::new(5, 0, 20, 8))
    );

    // right edge: shifted left
    assert_eq!(place(cell(75, 20), 20, 2, area, true).map(|rect| rect.x), Some(60));

    // below first
    assert_eq!(
        place(Rect::new(0, 2, 20, 1), 30, 3, area, false),
        Some(Rect::new(0, 3, 30, 5))
    );
    assert_eq!(place(cell(0, 1), 10, 3, Rect::new(0, 0, 80, 3), true), None);
}

#[test]
fn below_the_trigger_else_beside_the_box() {
    let screen = Rect::new(0, 0, 80, 30);
    let at = |y| Position::new(9, y);

    // the box at the top: the rows below the trigger's row, the anchor on the trigger
    let (above, room, anchor) = beside(screen, Rect::new(0, 4, 80, 10), at(6), 7);

    assert_eq!(
        (above, room, anchor),
        (false, Rect::new(0, 7, 80, 23), Rect::new(9, 6, 1, 1))
    );
    assert_eq!(place(anchor, 20, 5, room, above), Some(Rect::new(9, 7, 20, 7)));

    // the box at the bottom: 0 room below the trigger, above the box
    let (above, room, anchor) = beside(screen, Rect::new(0, 24, 80, 5), at(26), 7);

    assert_eq!(
        (above, room, anchor),
        (true, Rect::new(0, 0, 80, 24), Rect::new(9, 24, 1, 1))
    );
}

#[test]
fn submenu_right_then_left_then_above() {
    let area = Rect::new(0, 0, 80, 30);
    let parent = Rect::new(10, 10, 20, 6);

    assert_eq!(
        place_beside(parent, 12, 30, 4, area, parent),
        Some(Rect::new(30, 11, 30, 6))
    );

    // 0 room right: left
    let parent = Rect::new(50, 10, 20, 6);

    assert_eq!(
        place_beside(parent, 12, 30, 4, area, parent),
        Some(Rect::new(20, 11, 30, 6))
    );

    // 0 room on both sides: above the open dropdowns, at the parent's column (shifted to fit)
    let parent = Rect::new(40, 10, 30, 6);
    let stack = Rect::new(5, 8, 65, 8);

    assert_eq!(
        place_beside(parent, 12, 50, 4, area, stack),
        Some(Rect::new(30, 2, 50, 6))
    );

    // less room above than rows: cut to the room
    assert_eq!(
        place_beside(parent, 12, 50, 10, Rect::new(0, 3, 80, 13), stack),
        Some(Rect::new(30, 3, 50, 5))
    );

    // 0 room above: below them
    assert_eq!(
        place_beside(parent, 12, 50, 4, Rect::new(0, 7, 80, 23), stack),
        Some(Rect::new(30, 16, 50, 6))
    );

    // bottom edge: moved up
    let parent = Rect::new(0, 20, 10, 8);

    assert_eq!(
        place_beside(parent, 27, 20, 10, area, parent).map(|rect| (rect.y, rect.height)),
        Some((18, 12))
    );
}

#[test]
fn submenu_without_room_never_over_the_parent() {
    let area = Rect::new(0, 0, 40, 8);
    let parent = Rect::new(5, 1, 30, 6);

    let beside = place_beside(parent, 3, 20, 4, area, parent);
    let instead = in_place_of(parent, 38, area);

    assert_eq!(beside, None);
    assert_eq!(instead, Rect::new(2, 1, 38, 6));
}

#[test]
fn a_label_opens_each_section_and_scrolls_in_with_its_1st_row() {
    let lines = sectioned(&["context", "context", "thread", "agents"]);

    assert_eq!(
        lines,
        [
            Entry::Section("context"),
            Entry::Row(0),
            Entry::Row(1),
            Entry::Section("thread"),
            Entry::Row(2),
            Entry::Section("agents"),
            Entry::Row(3),
        ]
    );

    // 3 lines shown: row 3 at the bottom; back up to row 2, its label comes along
    let down = fit_sectioned(0, 3, &lines, 3);
    let up = fit_sectioned(down, 2, &lines, 3);

    assert_eq!((down, up), (4, 3));
}

/// Where `place_beside` puts a submenu of WIDTH x ROWS for PARENT on a SCREEN: out of the screen
/// or over the parent.
fn beside_faults(screen: Rect, parent: Rect, width: u16, rows: usize) -> Option<String> {
    let area = place_beside(parent, parent.y + 1, width, rows, screen, parent)?;

    let outside = screen.union(area) != screen;
    let over = area.intersects(parent);

    (outside || over).then(|| format!("{screen:?} {parent:?} {width}x{rows}: {area:?}"))
}

#[test]
fn submenu_on_any_screen_inside_it_never_over_the_parent() {
    let screens = (10..=130u16)
        .step_by(8)
        .flat_map(|width| (3..=45u16).step_by(3).map(move |height| Rect::new(0, 0, width, height)));

    let found: Vec<String> = screens
        .flat_map(|screen| {
            let parents = (0..screen.width.saturating_sub(8))
                .step_by(9)
                .flat_map(move |x| (0..screen.height.saturating_sub(3)).step_by(4).map(move |y| (x, y)))
                .map(move |(x, y)| {
                    Rect::new(
                        x,
                        y,
                        8.max(screen.width / 3).min(screen.width - x),
                        3.max((screen.height - y) / 2),
                    )
                });

            parents.flat_map(move |parent| {
                [(12, 3), (40, 30)].map(|(width, rows)| beside_faults(screen, parent, width, rows))
            })
        })
        .flatten()
        .collect();

    assert_eq!(found, Vec::<String>::new());
}
