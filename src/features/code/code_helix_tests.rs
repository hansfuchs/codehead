use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

use super::*;
use crate::features::code::editors::editor_for;
use crate::features::code::session::Session;

fn text(session: &mut Session) -> String {
    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);

    session.draw(&mut buf, area);

    (0..24)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
        .collect()
}

/// The screen once Helix drew the last keys.
fn drawn(session: &mut Session) -> String {
    std::thread::sleep(Duration::from_millis(200));
    text(session)
}

/// The screen once it shows PART.
fn until(session: &mut Session, part: &str) -> String {
    let started = Instant::now();
    let mut shown = text(session);

    while !shown.contains(part) && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
        shown = text(session);
    }

    shown
}

/// A real Helix on `src/a.txt` and `b.txt`; None: 0 Helix on this machine.
fn helix(name: &str) -> Option<(Session, PathBuf)> {
    let dir = crate::infra::fixture::temp_dir(&format!("helix-{name}"));
    let lines = (1..40)
        .map(|line| format!("line {line}"))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";

    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/a.txt"), &lines).unwrap();
    std::fs::write(dir.join("b.txt"), &lines).unwrap();

    let editor = editor_for("hx", &dir, Some((Path::new("src/a.txt"), 5)))?;
    let (mut editor, worn) = crate::features::code::helix_theme::dress(editor, dir.join("owner.toml"));

    editor.argv.push("b.txt".into());
    editor
        .argv
        .splice(0..0, ["env".into(), format!("XDG_CACHE_HOME={}", dir.display())]);

    let mut session = Session::start(&dir, editor, 100, 24).expect("a pty");

    session.worn = worn;

    until(&mut session, "line 5");

    Some((session, dir))
}

fn types(session: &mut Session, keys: &str) {
    for typed in keys.chars() {
        let code = if typed == '^' {
            KeyCode::Esc
        } else {
            KeyCode::Char(typed)
        };

        session.key(KeyEvent::new(code, KeyModifiers::NONE));
    }
}

fn answer<T>(asked: Option<Receiver<T>>) -> T {
    asked
        .expect("an editor that answers")
        .recv_timeout(Duration::from_secs(10))
        .expect("an answer")
}

#[test]
fn the_place_the_selection_and_the_unsaved_files_are_known() {
    let _alone = crate::features::code::helix_alone();

    let Some((mut session, dir)) = helix("know") else {
        return;
    };

    let cursor = answer(session.know());

    types(&mut session, "xxx");
    let before = drawn(&mut session);
    let selected = answer(session.know());
    let after = text(&mut session);

    // in insert mode: the keys before and after the question land, the mode stays
    types(&mut session, ";iab");
    let asked = session.know();

    types(&mut session, "cd");
    let edited = answer(asked);
    let saved = answer(session.save());

    types(&mut session, "e^");
    let unsaved = answer(session.know()).unsaved;

    session.stop(true);

    let place = |first, last, text: &str| Place {
        file: "src/a.txt".into(),
        first,
        last,
        text: text.into(),
    };

    assert_eq!(cursor.place, Some(place(5, 5, "")));
    assert_eq!(cursor.unsaved, Some(vec![]));
    assert_eq!(selected.place, Some(place(5, 7, "line 5\nline 6\nline 7\n")));
    assert_eq!(before, after);
    assert_eq!(edited.unsaved, Some(vec!["src/a.txt".to_string()]));
    assert_eq!(saved, Some(vec![]));
    assert_eq!(unsaved, Some(vec!["src/a.txt".to_string()]));
    assert!(std::fs::read_to_string(dir.join("src/a.txt")).unwrap().contains("abcd"));
}

/// FILE read again; the files whose text stays.
fn reload(session: &Session, file: &str) -> Option<Vec<PathBuf>> {
    let mut locks = crate::features::code::locks::Locks::default();
    let (reply, answered) = std::sync::mpsc::channel();

    locks.reread(&session.root().join(file), Instant::now());
    let stale = locks.stale_in(session.root());

    session.run(move |keyboard| reply.send(keyboard.reload(&stale)).unwrap());

    answered.recv_timeout(Duration::from_secs(10)).expect("an answer")
}

#[test]
fn only_a_clean_file_is_read_again() {
    let _alone = crate::features::code::helix_alone();

    let Some((mut session, dir)) = helix("reload") else {
        return;
    };

    std::fs::write(dir.join("src/a.txt"), "an agent's\n").unwrap();
    let current = reload(&session, "src/a.txt");
    let shown = drawn(&mut session);

    types(&mut session, "imine ^");
    std::fs::write(dir.join("src/a.txt"), "newer\n").unwrap();
    let stays = reload(&session, "src/a.txt");
    let kept = drawn(&mut session);

    std::fs::write(dir.join("b.txt"), "behind\n").unwrap();
    let behind = reload(&session, "b.txt");

    types(&mut session, "gn");
    let other = drawn(&mut session);

    session.stop(true);

    assert!(current == Some(vec![]) && shown.contains("an agent's"), "{shown}");
    assert_eq!(stays, Some(vec!["src/a.txt".into()]));
    assert!(kept.contains("mine") && !kept.contains("newer"), "{kept}");
    assert!(behind == Some(vec![]) && other.contains("behind"), "{other}");
}

/// A key in the middle of a command is never broken: codehead waits, then says it does not know.
#[test]
fn a_half_typed_command_stays_whole() {
    let _alone = crate::features::code::helix_alone();

    let Some((mut session, _)) = helix("pending") else {
        return;
    };

    types(&mut session, "3");
    drawn(&mut session);
    let asked = answer(session.know());

    types(&mut session, "j");
    let known = answer(session.know());

    session.stop(true);

    assert_eq!(asked, Known::default());
    assert_eq!(known.place.map(|place| place.first), Some(8));
}

/// Helix's own message can come between the 2 keys of a command.
#[test]
fn a_half_typed_command_stays_whole_beside_a_message() {
    let _alone = crate::features::code::helix_alone();

    let Some((mut session, _)) = helix("message") else {
        return;
    };

    types(&mut session, ":sh sleep 1");
    session.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    types(&mut session, "g");

    let shown = until(&mut session, "Command run");
    let asked = answer(session.know());

    types(&mut session, "g");
    let known = answer(session.know());

    session.stop(true);

    assert!(shown.contains("Command run"), "{shown}");
    assert_eq!(asked, Known::default());
    assert_eq!(known.place.map(|place| place.first), Some(1));
}

/// `text` as a terminal shows it, the cursor shown at COLUMN of the 2nd row.
fn screen(text: &str, column: usize) -> Term<alacritty_terminal::event::VoidListener> {
    let size = alacritty_terminal::term::test::TermSize::new(30, 5);
    let mut term = Term::new(
        alacritty_terminal::term::Config::default(),
        &size,
        alacritty_terminal::event::VoidListener,
    );
    let mut parser: alacritty_terminal::vte::ansi::Processor = alacritty_terminal::vte::ansi::Processor::new();

    parser.advance(
        &mut term,
        format!("{}\x1b[2;{}H", text.replace('\n', "\r\n"), column + 1).as_bytes(),
    );

    term
}

#[test]
fn code_that_ends_like_a_count_is_no_list() {
    let code = screen("  1 fn half() {  │\n  2 // page 1/2  │\n  3 }            │", 4);
    let list = screen("┌────────────────┐\n│ab          2/40│\n│────────────────│", 3);

    assert!(!prompts(&code));
    assert!(prompts(&list));
}

#[test]
fn a_cut_or_odd_name_can_be_the_file() {
    let file = Path::new("src/features/code/mod.rs");

    assert!(same_file("src/fea…/mod.rs", file));
    assert!(same_file("./src/features/code/mod.rs", file));
    assert!(!same_file("src/mod.rs", file));
    assert!(same_file("docs/ bersicht.md", Path::new("docs/ übersicht.md")));
}

#[test]
fn an_answer_without_its_end_has_no_name() {
    let here = |answer| parse_here(answer).unwrap();

    assert_eq!(here(" n 12 src/a b.rs · ").file.as_deref(), Some("src/a b.rs"));
    assert_eq!(here(" i 3 src/very/lo").file, None);
    assert_eq!(parse_here(""), None);
}

/// More open files than Helix's list has rows: codehead turns its pages.
#[test]
fn every_unsaved_file_is_known_however_many() {
    let _alone = crate::features::code::helix_alone();

    let Some((mut session, dir)) = helix("many") else {
        return;
    };

    let files: Vec<String> = (0..40).map(|at| format!("f{at:02}.txt")).collect();

    for (at, file) in files.iter().enumerate() {
        std::fs::write(dir.join(file), "text\n").unwrap();
        types(&mut session, &format!(":o {file}"));
        session.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));

        if at < 30 {
            types(&mut session, "ix^");
        }
    }

    until(&mut session, "f39.txt  ");

    let unsaved = answer(session.know()).unsaved.map(|mut files| {
        files.sort();
        files
    });

    std::fs::write(dir.join("f35.txt"), "behind\n").unwrap();
    let behind = reload(&session, "f35.txt");

    types(&mut session, ":o f35.txt");
    session.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let shown = until(&mut session, "behind");

    session.stop(true);

    assert_eq!(unsaved.as_deref(), Some(&files[..30]));
    assert!(behind == Some(vec![]) && shown.contains("behind"), "{shown}");
}

#[test]
fn a_cut_name_leads_to_the_changed_file() {
    let dir = crate::infra::fixture::temp_dir("helix-cut-name");
    let long = "src/a_folder_with_a_long_name/another_long_folder/file.rs";
    let start = std::time::SystemTime::UNIX_EPOCH;
    let later = std::time::SystemTime::now() + Duration::from_secs(60);

    crate::infra::git::stdout(&dir, &["init", "-q"]).unwrap();
    std::fs::create_dir_all(dir.join(long).parent().unwrap()).unwrap();
    std::fs::write(dir.join(long), "x").unwrap();

    assert_eq!(
        changed_files(&dir, "src/a_fold…folder/file.rs", start),
        [PathBuf::from(long)]
    );
    assert_eq!(changed_files(&dir, long, start), [PathBuf::from(long)]);
    assert_eq!(changed_files(&dir, "src/a_fold…folder/file.rs", later).len(), 0);
}
