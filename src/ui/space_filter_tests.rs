use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::{ANY, choices, draw, passes, pick, set_pick, step};
use crate::domain::spaces::Space;

fn space(id: &str, color: &str) -> Space {
    Space {
        id: id.into(),
        name: id.into(),
        color: color.into(),
        ..Space::default()
    }
}

#[test]
fn the_row_counts_each_space_and_steps_wrapping() {
    let spaces = [space("work", "sky"), space("personal", "mauve")];
    let items = [Some("work"), Some("work"), Some("personal"), None];
    let row = choices(&spaces, &items, true);
    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));

    set_pick(None);
    draw(&mut buf, Rect::new(0, 0, 80, 1), &row, true);
    let text: String = buf.content.iter().map(ratatui::buffer::Cell::symbol).collect();

    assert!(
        text.contains("space      all 4   ▪ work 2   ▪ personal 1   any space 1"),
        "{text}"
    );

    step(&row, -1);

    assert_eq!(pick().as_deref(), Some(ANY));

    step(&row, 1);
    step(&row, 1);

    assert_eq!(pick().as_deref(), Some("work"));
}

#[test]
fn passes_any_space_only_without_space() {
    assert!(passes(None, Some("work")));
    assert!(passes(Some("work"), Some("work")));
    assert!(!passes(Some("work"), None));
    assert!(passes(Some(ANY), None));
    assert!(!passes(Some(ANY), Some("work")));
}

#[test]
fn the_picked_mark_takes_the_pill_color_and_the_others_their_space_color() {
    let spaces = [space("work", "sky"), space("personal", "mauve")];
    let row = choices(&spaces, &[Some("work")], false);
    let mut buf = Buffer::empty(Rect::new(0, 0, 80, 1));

    set_pick(Some("work".into()));
    draw(&mut buf, Rect::new(0, 0, 80, 1), &row, true);
    let marks: Vec<&ratatui::buffer::Cell> = buf.content.iter().filter(|cell| cell.symbol() == "▪").collect();

    assert_eq!(marks[0].fg, crate::ui::theme::pill().fg.unwrap_or_default());
    assert_eq!(marks[1].fg, super::color("mauve"));
    assert!(!marks[1].modifier.contains(ratatui::style::Modifier::BOLD));

    set_pick(None);
}
