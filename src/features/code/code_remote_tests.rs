//! Flow stands in as a socket that speaks its debug console: the real Flow is 0 part of CI.

use std::os::unix::net::UnixListener;

use super::*;

fn socket(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("codehead-remote-{name}-{}.sock", std::process::id()));

    let _ = std::fs::remove_file(&path);

    path
}

/// A Flow that takes 1 command and says ANSWER; what it read.
fn flow(listener: UnixListener, answer: &'static str) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut command = [0; 256];

        stream.write_all(FLOW_PROMPT.as_bytes()).unwrap();
        let read = stream.read(&mut command).unwrap();

        stream.write_all(format!("{answer}{FLOW_PROMPT}").as_bytes()).unwrap();

        String::from_utf8_lossy(&command[..read]).into_owned()
    })
}

#[test]
fn flow_gets_the_file_and_the_line() {
    let path = socket("ok");
    let server = flow(UnixListener::bind(&path).unwrap(), "");

    let done = run_flow(&path, &editors::navigate(Path::new("/repo/it's \"a\".rs"), 0));

    assert_eq!(done, Ok(()));
    assert_eq!(
        server.join().unwrap(),
        "tui [\"cmd\",\"navigate\",{\"file\":\"/repo/it's \\\"a\\\".rs\",\"line\":1}]\n"
    );
}

#[test]
fn flows_error_is_the_toast() {
    let path = socket("error");
    let server = flow(UnixListener::bind(&path).unwrap(), "error: FileNotFound\n");

    let done = run_flow(&path, "tui []\n");

    assert_eq!(done, Err("FileNotFound".into()));

    server.join().unwrap();
}

#[test]
fn a_flow_that_listens_a_moment_later_still_gets_the_file() {
    let path = socket("late");
    let bound = path.clone();

    let server = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        flow(UnixListener::bind(bound).unwrap(), "").join().unwrap()
    });

    let done = run_flow(&path, "tui []\n");

    assert_eq!(done, Ok(()));
    assert_eq!(server.join().unwrap(), "tui []\n");
}

#[test]
fn an_editor_without_a_socket_takes_0_file() {
    let editor = Editor {
        name: "Helix".into(),
        argv: vec!["hx".into()],
        open: crate::features::code::Open::Restart,
        socket: None,
    };

    assert!(!open(&editor, Path::new("/repo/a.rs"), 1, "a.rs:1"));
}

#[test]
fn a_flow_in_a_prompt_of_its_own_ends_the_wait() {
    let path = socket("silent");
    let _listener = UnixListener::bind(&path).unwrap();

    let done = run_flow(&path, "tui []\n");

    assert_eq!(done, Err("0 answer in 3 s (a prompt open in it?)".into()));
}
