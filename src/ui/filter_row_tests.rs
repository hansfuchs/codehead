use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier};

use super::{Look, count, draw_input, draw_text, mark};
use crate::ui::textarea::TextArea;
use crate::ui::theme;

fn look(focused: bool) -> Look<'static> {
    Look {
        place: "threads",
        focused,
        matches: "name or branch",
        count: "3 of 41",
        ..Look::default()
    }
}

fn drawn(width: u16, height: u16, text: &str, look: &Look) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();

    terminal
        .draw(|frame| draw_text(frame, frame.area(), text, look))
        .unwrap();

    terminal.backend().buffer().clone()
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn the_title_names_the_place_and_the_count_ends_it() {
    let buf = drawn(40, 2, "log", &look(true));

    assert_eq!(row(&buf, 0), format!(" search → threads{:>22} ", "3 of 41"));
    assert_eq!(row(&buf, 1).trim_end(), " › log▏");
    assert_eq!(buf[(1, 0)].fg, theme::pal().accent);
    assert_eq!(buf[(0, 0)].bg, theme::pal().surface0);
    assert_eq!(buf[(0, 1)].bg, theme::section());
}

#[test]
fn a_narrow_box_drops_the_place_and_keeps_the_count() {
    let buf = drawn(20, 2, "log", &look(true));

    assert_eq!(row(&buf, 0), " search     3 of 41 ");
}

#[test]
fn one_row_is_the_query_alone() {
    let buf = drawn(40, 1, "log", &look(true));

    assert_eq!(row(&buf, 0).trim_end(), " › log▏");
}

#[test]
fn an_empty_box_says_how_to_get_in_then_what_it_matches() {
    let without_keys = drawn(40, 2, "", &look(false));
    let with_keys = drawn(40, 2, "", &look(true));

    assert_eq!(row(&without_keys, 1).trim_end(), " › ctrl+f: search");
    assert_eq!(without_keys[(1, 1)].fg, theme::muted().fg.unwrap());
    assert_eq!(row(&with_keys, 1).trim_end(), " › ▏name or branch");
}

#[test]
fn an_input_keeps_the_boxs_bg_and_its_cells_take_clicks() {
    let mut input = TextArea::new(true, "");
    let mut terminal = Terminal::new(TestBackend::new(40, 2)).unwrap();

    terminal
        .draw(|frame| draw_input(frame, frame.area(), &mut input, &look(false)))
        .unwrap();

    let buf = terminal.backend().buffer();

    assert_eq!(row(buf, 1).trim_end(), " › ctrl+f: search");
    assert_eq!(buf[(10, 1)].bg, theme::section());
    assert_eq!(input.area(), Rect::new(3, 1, 36, 1));
}

#[test]
fn the_count_needs_a_query() {
    assert_eq!(count(" ", 41, 41), "");
    assert_eq!(count("log", 0, 41), "0 of 41");
}

#[test]
fn marks_underline_each_word_and_keep_a_pills_text_color() {
    let pal = theme::pal();
    let mut buf = Buffer::with_lines(["Fix the Login", "login form   "]);

    theme::fill_over(&mut buf, Rect::new(0, 1, 13, 1), pal.accent);
    mark(&mut buf, Rect::new(0, 0, 13, 2), "fix LOG");

    assert_eq!(buf[(0, 0)].fg, pal.accent);
    assert_eq!(buf[(8, 0)].fg, pal.accent);
    assert!(buf[(8, 0)].modifier.contains(Modifier::UNDERLINED));
    assert_eq!(buf[(11, 0)].fg, Color::Reset);
    assert_eq!(buf[(0, 1)].fg, Color::Reset);
    assert!(buf[(0, 1)].modifier.contains(Modifier::UNDERLINED));
}
