use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::Config;
use alacritty_terminal::vte::ansi::Processor;

use super::*;

struct Size(usize, usize);

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.1
    }

    fn screen_lines(&self) -> usize {
        self.1
    }

    fn columns(&self) -> usize {
        self.0
    }
}

/// A 10x3 terminal fed BYTES, drawn into a buffer at (2, 1).
fn drawn(bytes: &[u8]) -> (Buffer, Option<Position>) {
    drawn_after(bytes, |_| {})
}

/// The same, with CHANGE made to the terminal before it is drawn.
fn drawn_after(bytes: &[u8], change: impl FnOnce(&mut Term<VoidListener>)) -> (Buffer, Option<Position>) {
    let mut term = Term::new(Config::default(), &Size(10, 3), VoidListener);
    let mut parser: Processor = Processor::new();

    parser.advance(&mut term, bytes);
    change(&mut term);

    let mut buf = Buffer::empty(Rect::new(0, 0, 14, 5));
    let cursor = draw_grid(&term, &mut buf, Rect::new(2, 1, 10, 3));

    (buf, cursor)
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..buf.area.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn text_lands_at_the_area_with_the_cursor_after_it() {
    let (buf, cursor) = drawn(b"fn main\r\n  ok");

    assert_eq!(row(&buf, 1), "  fn main     ");
    assert_eq!(row(&buf, 2), "    ok        ");
    assert_eq!(cursor, Some(Position::new(6, 2)));
}

#[test]
fn named_colors_stay_indexed_and_truecolor_stays_rgb() {
    let (buf, _) = drawn(b"\x1b[31;1mA\x1b[0m\x1b[38;2;1;2;3;7mB");

    let red = buf[(2, 1)].style();
    let rgb = buf[(3, 1)].style();

    assert_eq!(red.fg, Some(Color::Indexed(1)));
    assert!(red.add_modifier.contains(Modifier::BOLD));
    assert_eq!(rgb.fg, Some(Color::Rgb(1, 2, 3)));
    assert!(rgb.add_modifier.contains(Modifier::REVERSED));
    assert_eq!(buf[(4, 1)].style().bg, Some(Color::Reset));
}

#[test]
fn a_hidden_cursor_is_not_placed() {
    let (_, cursor) = drawn(b"x\x1b[?25l");

    assert_eq!(cursor, None);
}

#[test]
fn a_wide_char_takes_2_cells() {
    let (buf, _) = drawn("日x".as_bytes());

    assert_eq!(buf[(2, 1)].symbol(), "日");
    assert_eq!(buf[(4, 1)].symbol(), "x");
}

#[test]
fn a_scrolled_terminal_shows_the_older_lines_and_no_cursor() {
    let (buf, cursor) = drawn_after(b"one\r\ntwo\r\nthree\r\nfour\r\nfive", |term| {
        term.scroll_display(Scroll::Delta(2));
    });

    assert_eq!(row(&buf, 1), "  one         ");
    assert_eq!(row(&buf, 3), "  three       ");
    assert_eq!(cursor, None);
}

#[test]
fn selected_text_is_marked_and_the_rest_is_not() {
    let (buf, _) = drawn_after(b"fn main", |term| {
        let start = Point::new(Line(0), Column(3));
        let mut selection = Selection::new(SelectionType::Simple, start, Side::Left);

        selection.update(Point::new(Line(0), Column(6)), Side::Right);
        term.selection = Some(selection);
    });

    assert_ne!(buf[(5, 1)].style(), buf[(2, 1)].style());
    assert_eq!(buf[(5, 1)].style(), buf[(8, 1)].style());
    assert_eq!(buf[(9, 1)].style(), buf[(2, 1)].style());
}

/// GNU ls pads with tabs: the real terminal never gets one.
#[test]
fn a_tab_is_blank_cells() {
    let (buf, _) = drawn(b"a\tb");

    assert_eq!(row(&buf, 1).trim(), "a       b");
}
