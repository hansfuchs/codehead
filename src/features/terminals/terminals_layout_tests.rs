use super::*;

fn body(width: u16, height: u16) -> Rect {
    Rect::new(0, 1, width, height)
}

fn shown(chat: Option<u16>, bottom: bool) -> Wants {
    Wants {
        chat,
        terminals: true,
        terminal_keys: true,
        shape: Shape {
            bottom,
            ..Shape::default()
        },
        ..Wants::default()
    }
}

#[test]
fn the_terminals_are_a_column_or_a_panel_under_the_editor() {
    let side = layout(body(140, 40), shown(None, false));
    let bottom = layout(body(140, 40), shown(None, true));

    assert_eq!(side.editor, Rect::new(0, 1, 94, 40));
    assert_eq!(side.panel, Rect::new(94, 1, 46, 40));
    assert_eq!(side.tiles(1, 0), [(0, Rect::new(95, 2, 44, 36))]);
    assert_eq!(side.actions(), Rect::new(95, 39, 44, 1));
    assert_eq!(bottom.editor, Rect::new(0, 1, 140, 26));
    assert_eq!(bottom.panel, Rect::new(0, 27, 140, 14));
    assert_eq!(bottom.tiles(1, 0), [(0, Rect::new(0, 27, 140, 14))]);
}

#[test]
fn the_chat_is_over_the_terminals_in_one_column_and_beside_them_at_the_bottom() {
    let side = layout(body(140, 40), shown(Some(10), false));
    let bottom = layout(body(140, 40), shown(Some(10), true));

    assert_eq!(side.chat, Rect::new(94, 1, 46, 19));
    assert_eq!(side.panel, Rect::new(94, 21, 46, 20));
    assert_eq!(side.actions().y, 40);
    assert_eq!(bottom.chat, Rect::new(94, 1, 46, 40));
    assert_eq!(bottom.panel, Rect::new(0, 27, 94, 14));
}

#[test]
fn without_room_for_both_the_pane_with_the_keys_is_drawn() {
    let wants = shown(Some(10), false);
    let chat_keys = Wants {
        chat_keys: true,
        terminal_keys: false,
        ..wants
    };

    assert!(layout(body(140, 20), wants).chat.is_empty());
    assert!(layout(body(140, 20), chat_keys).panel.is_empty());
    assert!(layout(body(90, 40), wants).chat.is_empty());
    assert!(layout(body(90, 40), chat_keys).panel.is_empty());
    assert_eq!(layout(body(90, 40), chat_keys).chat, Rect::new(0, 24, 90, 17));
}

#[test]
fn a_low_screen_gives_all_of_it_to_the_terminals_while_they_have_the_keys() {
    let wants = shown(None, true);
    let elsewhere = Wants {
        terminal_keys: false,
        ..wants
    };

    assert_eq!(layout(body(90, 18), wants).panel, body(90, 18));
    assert!(layout(body(90, 18), wants).editor.is_empty());
    assert_eq!(layout(body(90, 18), elsewhere).editor, body(90, 18));
}

#[test]
fn each_tile_keeps_8_lines_or_40_columns_and_the_last_takes_the_rest() {
    let side = layout(body(140, 40), shown(None, false));
    let bottom = layout(body(140, 40), shown(None, true));

    assert_eq!(side.fits(), 3);
    assert_eq!(bottom.fits(), 3);

    let tiles = side.tiles(5, 4);

    assert_eq!(tiles.iter().map(|(at, _)| *at).collect::<Vec<_>>(), [2, 3, 4]);
    assert!(tiles.iter().all(|(_, tile)| text(*tile).height >= 8));

    let tiles = bottom.tiles(3, 0);

    assert_eq!(tiles[0].1.right() + 1, tiles[1].1.x);
    assert_eq!(tiles[2].1.right(), 140);
    assert!(tiles.iter().all(|(_, tile)| text(*tile).width >= 40));
}

#[test]
fn a_resize_stops_where_the_editor_would_get_too_small() {
    let wide = (0..40).fold(Shape::default(), |shape, _| resized(shape, body(140, 40), 4));
    let low = Shape {
        bottom: true,
        ..Shape::default()
    };
    let high = (0..40).fold(low, |shape, _| resized(shape, body(140, 40), 3));

    assert_eq!(wide.wider, 34);
    assert_eq!(resized(wide, body(140, 40), -4).wider, 30);
    assert_eq!(high.taller, 16);
    assert_eq!(resized(low, body(140, 40), -30).taller, 9 - 14);
}
