use super::tests::monitor;
use super::*;
use serde_json::json;
use std::process::Command;

#[test]
fn d_ends_the_selected_watch_and_its_process() {
    use ratatui::crossterm::event::KeyModifiers;

    if crate::infra::sandbox::skip_nested("the process list") {
        return;
    }

    // a real process whose command line holds the watch command
    let tag = format!(
        "codehead-monitor-end-{}-{}",
        std::process::id(),
        (crate::engine::now_ms() / 1000)
    );

    // a stand-in host runs the watch's shell; `; echo` keeps sh running, as it would exec the last command
    let fake = std::env::temp_dir().join(&tag);

    std::fs::create_dir_all(&fake).unwrap();
    let _ = std::fs::remove_file(fake.join("codehead"));

    std::os::unix::fs::symlink("/bin/sh", fake.join("codehead")).unwrap();
    std::fs::write(fake.join("host"), format!("sh -c 'sleep 30; echo {tag}'\n")).unwrap();
    let mut child = Command::new(fake.join("codehead"))
        .args(["host", "abc"])
        .current_dir(&fake)
        .spawn()
        .unwrap();
    let mut watch = monitor("watch1");

    watch["content"]["raw_input"]["command"] = json!(format!("sleep 30; echo {tag}"));
    let mut panel = Monitors {
        watches: parse(&[watch], 2000),
        thread: "abc".into(),
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };

    std::thread::sleep(std::time::Duration::from_millis(100));

    // d: asks (the watch stays); d again: ends it
    assert!(panel.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)));
    assert!(panel.armed && panel.watches.len() == 1);

    assert!(panel.key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::NONE)));
    assert!(panel.watches.is_empty() && !panel.popup.open);
    assert!(panel.take_note().unwrap().starts_with("monitor ended"));

    let status = child.wait().unwrap();

    assert!(!status.success(), "SIGTERM ended it");

    // a later read: still hidden
    panel.watches = parse(&[monitor("watch1")], 2000);
    panel.watches.retain(|watch| !panel.ended.contains(&watch.key()));

    assert!(panel.watches.is_empty());

    let _ = std::fs::remove_dir_all(&fake);
}

/// Only a process below a codehead host ends. The owner's own process with the same command line stays.
#[test]
fn a_watch_ends_only_processes_below_a_host() {
    let table = processes(
        "1 0 1 /sbin/init\n\
         10 1 10 /home/u/.local/bin/codehead host abc\n\
         11 10 11 bwrap --ro-bind / / -- claude\n\
         12 11 11 sh -c cargo watch -x test\n\
         20 1 20 zsh\n\
         21 20 21 sh -c cargo watch -x test\n",
    );

    let pids = agent_processes(&table, "cargo watch -x test", "abc", 99);

    assert_eq!(pids, [12]);
}

/// A shell that leads its own group: the group ends, grandchildren too. Else: the shell, then its children.
#[test]
fn a_shell_that_leads_its_group_ends_with_its_group() {
    let table = processes(
        "10 1 10 /bin/codehead host abc\n\
         11 10 11 claude -p\n\
         12 11 12 /bin/zsh -c eval 'bun run ci:local > \"$L\" 2>&1'\n\
         13 12 12 bun run ci:local\n\
         14 13 12 turbo run test\n\
         20 11 11 sh -c make all\n\
         21 20 11 make all\n",
    );

    assert_eq!(targets(&table, &[12]), [Target::Group(12)]);
    assert_eq!(targets(&table, &[20]), [Target::Process(20), Target::Process(21)]);
}

/// The shell's `eval '…'` holds a `'` of the command as `'\''`: the watch still finds it.
#[test]
fn a_command_with_quotes_matches_its_eval_line() {
    let table = processes(
        "10 1 10 /bin/codehead host abc\n\
         12 10 12 /bin/zsh -c eval 'grep -r '\\''a b'\\'' src' < /dev/null\n",
    );

    assert_eq!(agent_processes(&table, "grep -r 'a b' src", "abc", 99), [12]);
}

/// The same command in another thread, or a longer one, is another watch's. 2 spaces, tabs and 2 lines still match.
#[test]
fn a_watch_ends_only_its_own_command_in_its_own_thread() {
    let table = processes(
        "10 1 10 /bin/codehead host abc\n\
         11 10 11 zsh -c eval 'cargo watch' < /dev/null\n\
         12 10 12 zsh -c eval 'cargo watch -x test' < /dev/null\n\
         13 10 13 zsh -c eval 'cd /repo && sleep 5?make  run' < /dev/null\n\
         20 1 20 /bin/codehead host other\n\
         21 20 21 zsh -c eval 'cargo watch' < /dev/null\n",
    );
    let ended = |command: &str| agent_processes(&table, command, "abc", 99);

    assert_eq!(ended("cargo watch"), [11]);
    assert_eq!(ended("cargo  watch -x\ttest"), [12]);
    assert_eq!(ended("cd /repo  && sleep 5\nmake run\n"), [13]);
    assert_eq!(ended("cd /repo && sleep 5\nmake other"), Vec::<u32>::new());
}
