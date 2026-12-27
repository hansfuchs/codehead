use super::*;

const SIZE: (u16, u16) = (60, 12);

/// A folder of its own per test, removed at its end.
struct Checkout(PathBuf);

impl Checkout {
    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Checkout {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn checkout() -> Checkout {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let next = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);

    Checkout(crate::infra::fixture::temp_dir(&format!("terminals-{next}")))
}

/// Waits until READY says yes to DIR's terminals.
fn wait(dir: &Path, what: &str, mut ready: impl FnMut(&mut Terminals) -> bool) {
    let started = Instant::now();

    while !with(dir, &mut ready) {
        assert!(started.elapsed() < Duration::from_secs(8), "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn numbers(terminals: &Terminals) -> Vec<usize> {
    terminals.all.iter().map(|terminal| terminal.number).collect()
}

fn type_in(dir: &Path, text: &str) {
    with(dir, |terminals| {
        let pty = terminals.now().and_then(|terminal| terminal.pty.as_ref());

        pty.expect("a shell").write(text.as_bytes().to_vec());
    });
}

#[test]
fn a_tile_stands_next_to_its_terminal_and_numbers_stay() {
    let dir = checkout();

    with(dir.path(), |terminals| {
        terminals.add(false, SIZE).expect("1");
        terminals.add(false, SIZE).expect("2");
        terminals.go(1);
        terminals.add(true, SIZE).expect("3, tiled with 1");

        assert_eq!(numbers(terminals), [1, 3, 2]);
        assert_eq!(terminals.group(terminals.current), [1, 3]);

        terminals.end(1);

        assert_eq!((numbers(terminals), terminals.current), (vec![3, 2], 3));

        terminals.add(false, SIZE).expect("the free number again");

        assert_eq!((numbers(terminals), terminals.current), (vec![3, 2, 1], 1));
    });

    end_in(dir.path());
}

#[test]
fn the_neighbour_gets_the_keys_then_the_one_before() {
    let dir = checkout();

    with(dir.path(), |terminals| {
        for tiled in [false, false, true, true] {
            terminals.add(tiled, SIZE).expect("room");
        }

        terminals.open = true;
        terminals.go(3);
        terminals.end(3);

        assert_eq!(terminals.current, 4);

        terminals.end(4);

        assert_eq!(terminals.current, 2);

        terminals.end(2);

        assert_eq!((terminals.current, terminals.open), (1, true));

        terminals.end(1);

        assert_eq!((terminals.current, terminals.open), (0, false));
    });
}

#[test]
fn a_tenth_is_refused_and_ends_none() {
    let dir = checkout();

    with(dir.path(), |terminals| {
        for _ in 0..MOST {
            terminals.add(false, SIZE).expect("room");
        }

        assert_eq!(terminals.add(false, SIZE), Err(FULL));
        assert_eq!(terminals.all.len(), MOST);
    });

    end_in(dir.path());
}

#[test]
fn a_shell_works_in_the_checkout_and_exit_ends_it() {
    let dir = checkout();

    with(dir.path(), |terminals| terminals.add(false, SIZE)).expect("a shell");
    type_in(dir.path(), "pwd\r");
    let path = dir.path().canonicalize().expect("a path").display().to_string();

    wait(dir.path(), "pwd", |terminals| {
        terminals.all[0].visible().replace('\n', "").contains(&path)
    });

    type_in(dir.path(), "exit 0\r");

    wait(dir.path(), "exit", |terminals| {
        terminals.reap();
        terminals.all.is_empty()
    });
}

#[test]
fn a_command_has_its_name_while_it_runs() {
    let dir = checkout();

    // macOS: the program without its arguments (`infra::pty::running`)
    let named = if cfg!(target_os = "macos") { "sleep" } else { "sleep 60" };

    with(dir.path(), |terminals| terminals.add(false, SIZE)).expect("a shell");

    assert_eq!(with(dir.path(), |terminals| terminals.all[0].name().to_string()), "sh");

    type_in(dir.path(), "sleep 60\r");

    wait(dir.path(), "sleep", |terminals| {
        terminals.all[0].running().as_deref() == Some(named)
    });

    assert!(commands().contains(&named.to_string()));

    let started = Instant::now();

    end_in(dir.path());

    assert!(started.elapsed() < Duration::from_secs(4));
    assert!(with(dir.path(), |terminals| terminals.all.is_empty()));
}

#[test]
fn a_failure_counts_until_the_owner_looks() {
    let dir = checkout();

    with(dir.path(), |terminals| terminals.add(false, SIZE)).expect("a shell");
    type_in(dir.path(), "printf '\\033]133;C\\007\\033]133;D;101\\007'\r");
    wait(dir.path(), "the mark", |terminals| terminals.missed() == Some((1, 1)));

    with(dir.path(), |terminals| {
        assert_eq!(terminals.all[0].state(), State::Failed(101));

        terminals.all[0].look();

        assert_eq!(terminals.missed(), None);
        assert_eq!(terminals.all[0].state(), State::Failed(101));
    });

    end_in(dir.path());
}

#[test]
fn a_shell_that_fails_at_once_stays_and_says_why() {
    let dir = checkout();

    with(dir.path(), |terminals| terminals.add(false, SIZE)).expect("a shell");
    type_in(dir.path(), "echo broken config; exit 3\r");

    wait(dir.path(), "the reason", |terminals| {
        terminals.reap();
        terminals.all[0].state() == State::NoStart
    });

    with(dir.path(), |terminals| {
        let why = terminals.all[0].failure.clone().unwrap_or_default();

        assert!(why.contains("broken config"), "{why}");

        terminals.again(SIZE);

        assert_eq!(terminals.all[0].state(), State::Idle);
    });

    end_in(dir.path());
}

#[test]
fn a_checkout_that_is_gone_ends_its_shells() {
    let dir = checkout();
    let path = dir.path().to_path_buf();

    with(&path, |terminals| terminals.add(false, SIZE)).expect("a shell");
    std::fs::remove_dir_all(&path).expect("removed");
    reap();

    assert!(with(&path, |terminals| terminals.all.is_empty()));
}

#[test]
fn the_output_file_is_the_owners_alone_and_goes_with_its_shell() {
    use std::os::unix::fs::PermissionsExt;

    let dir = checkout();

    with(dir.path(), |terminals| terminals.add(false, SIZE)).expect("a shell");
    type_in(dir.path(), "echo a$((40 + 2))z\r");

    wait(dir.path(), "the output", |terminals| {
        terminals.all[0].visible().contains("a42z")
    });

    let path = with(dir.path(), |terminals| terminals.output(1)).expect("a file");
    let text = std::fs::read_to_string(&path).expect("text");
    let mode = std::fs::metadata(&path).expect("a mode").permissions().mode();

    assert!(text.contains("a42z") && !text.contains("oldest lines"), "{text}");
    assert_eq!(mode & 0o077, 0);

    end_in(dir.path());

    assert!(!path.exists());
}
