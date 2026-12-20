use super::*;
use crate::features::code::turns::{Owner, Who};

const AREA: Rect = Rect::new(0, 0, 80, 24);
const BEFORE: &str = "fn main() {\n    let name = read_name();\n\n    greet(&name);\n}\n";

fn root() -> &'static Path {
    Path::new("/repo")
}

fn kira() -> Who {
    Who {
        thread: "t".into(),
        agent: "KIRA".into(),
    }
}

/// KIRA has main.rs and changed its line 4.
fn locks(now: Instant) -> (Locks, String) {
    let mut locks = Locks::new();
    let file = root().join("main.rs");
    let after = BEFORE.replace("greet(&name)", "welcome(&name)");
    let clean = Owner {
        unsaved: Some(false),
        here: false,
    };

    locks.claim(&kira(), root(), &file, clean, now).unwrap();
    locks.snapshot(&kira(), &file, BEFORE.into(), now);
    locks.edited(&kira(), root(), &file, after.clone(), now);

    (locks, after)
}

/// An editor's cells on TEXT.
fn editor(text: &str) -> Buffer {
    let mut buf = Buffer::empty(AREA);

    for (y, line) in text.lines().enumerate() {
        buf.set_string(0, y as u16, format!(" {:>2}  {line}", y + 1), Style::new());
    }

    buf.set_string(0, 23, " NOR  main.rs", Style::new());
    buf
}

fn row(buf: &Buffer, y: u16) -> String {
    (0..AREA.width).map(|x| buf[(x, y)].symbol()).collect()
}

#[test]
fn a_locked_file_is_tinted_its_new_lines_more_and_its_status_names_the_agent() {
    let now = Instant::now();
    let (locks, text) = locks(now);
    let mut buf = editor(&text);

    Overlay::default().paint(&mut buf, AREA, &locks, root(), 0);

    let ground = |y: u16| buf[(30, y)].bg;

    assert_ne!(ground(0), Color::Reset);
    assert_eq!(ground(0), ground(1));
    assert_ne!(ground(0), ground(3), "the edited line");
    assert!(row(&buf, 23).starts_with(" KIRA "), "{}", row(&buf, 23));
    assert!(row(&buf, 23).ends_with(" locked "));
}

#[test]
fn an_open_file_keeps_only_its_new_lines_until_the_1st_key() {
    let now = Instant::now();
    let (mut locks, text) = locks(now);
    let mut open = editor(&text);
    let mut seen = editor(&text);

    locks.ended(&kira(), now);
    Overlay::default().paint(&mut open, AREA, &locks, root(), 0);
    locks.pressed(root(), now);
    Overlay::default().paint(&mut seen, AREA, &locks, root(), 0);

    assert_eq!(open[(30, 0)].bg, Color::Reset);
    assert_ne!(open[(30, 3)].bg, Color::Reset);
    assert_eq!(seen, editor(&text));
}

#[test]
fn only_the_edited_line_dissolves_once_the_editor_read_it() {
    let now = Instant::now();
    let (locks, text) = locks(now);
    let mut overlay = Overlay::default();
    let mut buf = editor(BEFORE);

    overlay.paint(&mut buf, AREA, &locks, root(), 0);

    let mut buf = editor(&text);

    overlay.paint(&mut buf, AREA, &locks, root(), 1);

    assert!(overlay.morph.is_some());
    assert!(
        row(&buf, 1).contains("let name = read_name();"),
        "another line is as it is"
    );
}

#[test]
fn the_row_takes_1_line_and_holds_its_text() {
    let now = Instant::now();
    let mut overlay = Overlay::default();
    let mut buf = Buffer::empty(AREA);
    let words = |text: &str, asks| Words {
        agent: "KIRA".into(),
        text: text.into(),
        hint: "alt+t: threads".into(),
        asks,
        live: Live::Off,
    };

    let mut draw = |words: Option<&Words>, at: Instant| {
        let editor = overlay.row(&mut buf, AREA, words, Live::Off, at);

        (editor.height, row(&buf, 23))
    };

    let first = draw(Some(&words("writes a.rs", false)), now);
    let early = draw(Some(&words("writes b.rs", false)), now + HOLD / 2);
    let late = draw(Some(&words("writes b.rs", false)), now + HOLD);
    let asks = draw(Some(&words("needs c.rs", true)), now + HOLD);
    let gone = draw(None, now + HOLD);

    assert_eq!((first.0, gone.0), (23, 24));
    assert!(
        first.1.starts_with(" KIRA  writes a.rs") && first.1.contains("alt+t"),
        "{}",
        first.1
    );
    assert!(early.1.contains("a.rs") && late.1.contains("b.rs") && asks.1.contains("needs c.rs"));
}

#[test]
fn the_question_stays_away_from_the_cursor() {
    let question = || {
        Some(Question {
            title: "KIRA needs main.rs".into(),
            detail: "It has edits you have not saved.",
            yes: "save, go on",
        })
    };

    let mut overlay = Overlay::default();
    let mut top = Buffer::empty(AREA);
    let mut low = Buffer::empty(AREA);

    overlay.question(&mut top, AREA, Some(Position::new(2, 2)), question());
    let below = overlay.yes;

    overlay.question(&mut low, AREA, Some(Position::new(70, 20)), question());
    let above = overlay.yes;

    overlay.question(&mut low, Rect::new(0, 0, 40, 24), None, question());

    assert!(below.x > 30 && below.y > 12);
    assert!(above.x < 10 && above.y < 12);
    assert!(
        row(&low, above.y).contains("ctrl+enter  save, go on · or type on"),
        "{}",
        row(&low, above.y)
    );
    assert_eq!(overlay.yes, Rect::default(), "0 room: the row has it");
}
