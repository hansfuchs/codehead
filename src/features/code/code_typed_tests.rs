//! A `sh` script stands in for Helix: the real one is 0 part of CI.

use std::time::{Duration, Instant};

use super::*;
use crate::features::code::{Editor, Open, Session};

/// A fake Helix on a 4 row screen: 3 keys (esc, esc, `:`) bring its prompt, the line typed into
/// it goes to the file `typed` of its dir. An empty prompt hints at the last command, as Helix's.
/// Byte by byte: `read` takes what comes after the line too.
const FAKE: &str = "stty -icanon -echo; printf '\\033[?1049h'
while dd bs=1 count=3 2>/dev/null >>keys; do
  printf '\\033[4;1H:%.9s' \"$line\"
  line=
  while byte=$(dd bs=1 count=1 2>/dev/null); [ -n \"$byte\" ]; do line=$line$byte; done
  printf '%s\\n' \"$line\" >>typed
  printf '\\033[2J'
done";

fn helix(name: &str, script: &str) -> (Session, std::path::PathBuf) {
    let dir = crate::infra::fixture::temp_dir(&format!("typed-{name}"));
    let editor = Editor {
        name: "Helix".into(),
        argv: vec!["sh".into(), "-c".into(), script.into()],
        open: Open::Typed,
        socket: None,
    };

    (Session::start(&dir, editor, 20, 4).expect("a pty"), dir)
}

fn open(session: &Session, file: &'static str, line: u32) -> Result<(), String> {
    let (tell, told) = std::sync::mpsc::channel();

    session.run(move |keyboard| tell.send(keyboard.open(Path::new(file), line)).unwrap());

    told.recv_timeout(Duration::from_secs(10)).expect("an answer")
}

#[test]
fn a_file_is_typed_into_the_prompt_the_old_buffer_closed_first() {
    let (session, dir) = helix("open", FAKE);

    let done = open(&session, "/repo/it's.rs", 7);

    let started = Instant::now();
    let mut typed = String::new();

    while typed.lines().count() < 2 && started.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(20));
        typed = std::fs::read_to_string(dir.join("typed")).unwrap_or_default();
    }

    let keys = std::fs::read_to_string(dir.join("keys")).unwrap();

    assert_eq!(done, Ok(()));
    assert_eq!(
        typed.lines().collect::<Vec<_>>(),
        [
            "\x1b[200~buffer-close '/repo/it''s.rs'\x1b[201~",
            "\x1b[200~open '/repo/it''s.rs:7'\x1b[201~"
        ]
    );
    assert!(keys.starts_with("\x1b\x1b:"), "{keys:?}");
}

/// `:` bound to something else, a prompt that never comes: 0 text goes in, the toast says why.
#[test]
fn without_a_prompt_nothing_is_typed() {
    let (session, dir) = helix("silent", "stty -icanon -echo; printf '\\033[?1049h'; exec cat >keys");

    let done = open(&session, "/repo/a.rs", 1);

    let keys = std::fs::read_to_string(dir.join("keys")).unwrap();

    assert!(done.unwrap_err().starts_with("0 prompt"));
    assert_eq!(keys, "\x1b\x1b:");
}

#[test]
fn a_file_name_never_becomes_a_command() {
    let shell = commands(Path::new("/repo/%sh{touch x}' b"), 0).unwrap();

    assert_eq!(shell[1], "open '/repo/%sh{touch x}'' b:1'");
    assert!(commands(Path::new("/repo/a\r:sh touch x"), 1).is_err());
    assert!(commands(Path::new("/repo/a\x1b[201~"), 1).is_err());
}
