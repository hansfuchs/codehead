use std::time::{Duration, Instant};

use ratatui::crossterm::event::{Event, KeyCode, KeyModifiers, MouseButton, MouseEventKind};

use super::*;
use crate::features::code::keyboard::row_text;

fn shell(script: &str) -> Editor {
    Editor {
        name: "sh".into(),
        argv: vec!["sh".into(), "-c".into(), script.into()],
        open: crate::features::code::Open::Restart,
        socket: None,
    }
}

fn first_row(session: &mut Session) -> String {
    let area = Rect::new(0, 0, 20, 4);
    let mut buf = Buffer::empty(area);

    session.draw(&mut buf, area);

    (0..20).map(|x| buf[(x, 0)].symbol()).collect()
}

/// The session's screen row 0 once it holds WANT (10 s at most: a loaded test machine).
fn wait_for(session: &mut Session, want: &str) -> String {
    let started = Instant::now();

    loop {
        let row = first_row(session);
        if row.contains(want) || started.elapsed() > Duration::from_secs(10) {
            return row;
        }

        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_key_reaches_the_program_and_its_output_the_grid() {
    let mut session = Session::start(
        Path::new("/"),
        shell("stty -echo; printf ready; read line; printf \" got:$line\"; sleep 0.2"),
        20,
        4,
    )
    .expect("a pty");

    wait_for(&mut session, "ready");

    for typed in "hi".chars() {
        session.key(KeyEvent::new(KeyCode::Char(typed), KeyModifiers::NONE));
    }

    session.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let row = wait_for(&mut session, "got:hi");

    assert!(row.contains("ready got:hi"), "{row:?}");
    assert!(session.touched);
}

/// ctrl+z in Helix: it stops itself, with 0 shell around it to bring it back.
#[test]
fn a_program_that_stops_itself_goes_on() {
    let mut session = Session::start(
        Path::new("/"),
        shell("printf ready; kill -STOP $$; printf ' back'; sleep 1"),
        20,
        4,
    )
    .expect("a pty");

    wait_for(&mut session, "ready");
    let started = Instant::now();

    while !first_row(&mut session).contains("back") && started.elapsed() < Duration::from_secs(10) {
        session.unstop();
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(first_row(&mut session).contains("ready back"));
}

#[test]
fn the_end_of_the_program_is_seen() {
    let session = Session::start(Path::new("/"), shell("exit 0"), 20, 4).expect("a pty");
    let started = Instant::now();

    while !session.exited() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }

    assert!(session.exited());

    session.stop(true);
}

#[test]
fn hover_leaves_it_untouched_a_press_drags_past_the_edge() {
    let mut session = Session::start(Path::new("/"), shell("sleep 2"), 20, 4).expect("a pty");
    let area = Rect::new(10, 0, 20, 4);
    let at = |kind, column| MouseEvent {
        kind,
        column,
        row: 1,
        modifiers: KeyModifiers::NONE,
    };

    session.mouse(at(MouseEventKind::Moved, 12), area);
    session.mouse(at(MouseEventKind::ScrollDown, 12), area);

    assert!(!session.touched);

    session.mouse(at(MouseEventKind::Down(MouseButton::Left), 12), area);
    session.mouse(at(MouseEventKind::Drag(MouseButton::Left), 2), area);

    assert!(session.touched && session.held);

    session.mouse(at(MouseEventKind::Up(MouseButton::Left), 2), area);

    assert!(!session.held);

    session.stop(false);
}

#[test]
fn the_cursor_shape_is_the_programs_once_it_asks() {
    let mut session = Session::start(
        Path::new("/"),
        shell("printf 'ready'; sleep 1; printf '\\033[6 q beam'; sleep 2"),
        20,
        4,
    )
    .expect("a pty");

    wait_for(&mut session, "ready");

    assert_eq!(session.cursor_shape(), 0);

    wait_for(&mut session, "beam");

    assert_eq!(session.cursor_shape(), 6);

    session.stop(false);
}

#[test]
fn a_hidden_var_is_unset_not_empty() {
    let mut session = Session::start(
        Path::new("/"),
        shell("printf \"${TERM_PROGRAM-unset}\"; sleep 1"),
        20,
        4,
    )
    .expect("a pty");

    let row = wait_for(&mut session, "unset");

    assert!(row.starts_with("unset"), "{row:?}");
}

/// The editor hears the window's focus: out on a blur, in again at the next key (a terminal without reports).
#[test]
fn the_focus_of_the_window_reaches_the_program() {
    use crate::features::code::window_event;

    let mut session = Session::start(
        Path::new("/"),
        shell("stty raw -echo; printf '\\033[?1004hready'; dd bs=1 count=9 2>/dev/null | tr '\\033' '^'; sleep 2"),
        20,
        4,
    )
    .expect("a pty");

    wait_for(&mut session, "ready");
    session.focus(true);
    window_event(&Event::FocusLost);
    session.focus(true);
    window_event(&Event::Key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE)));
    session.focus(true);

    let heard = wait_for(&mut session, "^[I^[O^[I");

    assert!(heard.contains("^[I^[O^[I"), "{heard}");

    session.stop(true);
}

/// The new-thread form opens beside the editor while codehead asks it: 0 list of codehead's shows.
#[test]
fn a_resize_under_the_veil_keeps_the_screen_before_it() {
    let mut session = Session::start(
        Path::new("/"),
        shell("stty -echo; printf ready; read line; printf list; sleep 2"),
        40,
        4,
    )
    .expect("a pty");
    let keyboard = session.keyboard.clone();

    let until = |text: &str| {
        keyboard.wait(Duration::from_secs(10), |term| {
            row_text(term, 0).contains(text).then_some(())
        })
    };

    until("ready");

    let row = keyboard.veiled(|| {
        keyboard.write(b"\r".to_vec());
        until("list");
        first_row(&mut session)
    });

    assert_eq!(row.trim_end(), "ready");
    assert!(first_row(&mut session).contains("list"));
}

/// An answer of the last question still in the bottom row is never part of what the owner sees.
#[test]
fn the_veil_leaves_out_an_old_answer() {
    let script = r"stty -echo; printf '\033[4;1Hmine'; read line; printf '\033[4;1Hcodehead F7'; sleep 2";
    let session = Session::start(Path::new("/"), shell(script), 40, 4).expect("a pty");
    let keyboard = session.keyboard.clone();

    let until = |text: &str| {
        keyboard.wait(Duration::from_secs(10), |term| {
            crate::features::code::keyboard::bottom_row(term)
                .starts_with(text)
                .then_some(())
        })
    };

    until("mine").expect("the owner's row");
    keyboard.keep_bottom();
    keyboard.write(b"\r".to_vec());
    until("codehead").expect("the answer");

    let area = Rect::new(0, 0, 40, 4);
    let mut buf = Buffer::empty(area);

    keyboard.veiled(|| keyboard.draw(&mut buf, area));

    let row: String = (0..area.width).map(|x| buf[(x, 3)].symbol()).collect();

    assert_eq!(row.trim_end(), "mine");
}

/// The editor is asked only once it had time to redraw at its new size, else the kept screen shows cut off.
#[test]
fn the_veil_waits_for_the_redraw_after_a_resize() {
    let session = Session::start(Path::new("/"), shell("sleep 2"), 40, 4).expect("a pty");
    let keyboard = session.keyboard.clone();
    let resized = Instant::now();

    session.resize(20, 4);
    let waited = keyboard.veiled(|| resized.elapsed());

    assert!(waited >= crate::features::code::keyboard::DRAWN, "{waited:?}");
}

/// The new-thread form closes while codehead still asks the editor: 0 blank strip where the form was.
#[test]
fn a_size_that_comes_back_under_the_veil_shows_its_last_screen() {
    let mut session =
        Session::start(Path::new("/"), shell("printf 'left        right'; sleep 2"), 20, 4).expect("a pty");
    let keyboard = session.keyboard.clone();

    wait_for(&mut session, "right");
    session.resize(10, 4);

    let row = keyboard.veiled(|| first_row(&mut session));

    assert_eq!(row.trim_end(), "left        right");
}
