use std::os::unix::process::CommandExt;

use super::*;
use crate::engine::harness::Session;
use crate::engine::host::Live;
use crate::engine::host::tests::test_host;

fn edit(id: &str, file: &str) -> Kind {
    Kind::Tool {
        id: id.into(),
        name: "Edit".into(),
        input: json!({"file_path": file}),
    }
}

fn ended(id: &str, ok: bool) -> Kind {
    Kind::ToolResult {
        id: id.into(),
        ok,
        output: String::new(),
    }
}

fn bash(id: &str, command: &str) -> Kind {
    Kind::Tool {
        id: id.into(),
        name: "Bash".into(),
        input: json!({"command": command}),
    }
}

#[test]
fn the_windows_hear_of_edits_and_of_runs_between_them() {
    let mut claims = EditClaims::default();
    let edited = News::Edited { file: "/r/a.rs".into() };

    let before = claims.news("KIRA", &bash("1", "cargo test"));
    let none = claims.news("KIRA", &edit("2", "/r/a.rs"));
    let edits = claims.news("KIRA", &ended("2", true));

    claims.held.insert("KIRA".into(), vec!["/r/a.rs".into()]);

    let runs = claims.news("KIRA", &bash("3", "cargo test"));
    let one_left = claims.news("KIRA", &ended("3", true));
    let ran = claims.news("KIRA", &ended("1", true));

    assert!(before.is_empty() && none.is_empty(), "0 file held");
    assert_eq!(edits, [edited]);
    assert_eq!(
        runs,
        [News::Running {
            what: "cargo test".into()
        }]
    );
    assert!(one_left.is_empty(), "another command still runs");
    assert_eq!(ran, [News::Ran]);
}

/// The turn's end forgets all of 1 agent, and ends its wait for a file.
#[test]
fn a_turn_end_clears_only_its_agent() {
    let mut claims = EditClaims::default();

    for agent in ["KIRA", "MILO"] {
        claims
            .held
            .insert(agent.into(), vec!["/r/a.rs".into(), "/r/b.rs".into()]);
        claims.refused.insert((agent.into(), "/r/a.rs".into()));
        claims.waiting.insert(agent.into(), Arc::default());
    }

    let waiting = Arc::downgrade(&claims.waiting["KIRA"]);

    let news = claims.news("KIRA", &Kind::Leave);

    assert_eq!(news, [News::Ended]);
    assert!(waiting.upgrade().is_none());
    assert_eq!(claims.refused.len(), 1);
    assert!(claims.reminder("KIRA", &[]).is_none());

    let reminder = claims.reminder("MILO", &["/r/a.rs".into()]).unwrap();

    assert!(
        reminder.contains("/r/b.rs") && !reminder.contains("/r/a.rs"),
        "{reminder}"
    );
}

/// What the harness of a host with session KIRA reads after RUN.
fn answered(tag: &str, run: impl FnOnce(&mut Host)) -> String {
    let file = crate::infra::fixture::temp_dir(tag).join("stdin");
    let child = std::process::Command::new("cat")
        .stdin(std::process::Stdio::piped())
        .stdout(std::fs::File::create(&file).unwrap())
        .process_group(0)
        .spawn()
        .unwrap();
    let (htx, _harness) = std::sync::mpsc::channel();
    let mut host = test_host(format!("claims-{tag}"), htx);

    host.sessions.insert(
        "KIRA".into(),
        Live {
            session: Session::on(child),
            busy: true,
            interrupted: false,
            mcp: String::new(),
            access: String::new(),
            login: String::new(),
            signed: 0,
            exited: None,
            behind: crate::engine::host::compact::Behind::default(),
        },
    );
    run(&mut host);

    let started = Instant::now();

    while std::fs::read_to_string(&file).unwrap().is_empty() && started.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(5));
    }

    host.sessions.get_mut("KIRA").unwrap().session.kill();

    std::fs::read_to_string(&file).unwrap()
}

#[test]
fn an_edit_with_no_window_goes_on_at_once() {
    let output = answered("free", |host| {
        host.edit_hook(
            "KIRA",
            "req1".into(),
            &json!({"callback_id": "pre", "input": {"tool_name": "Edit", "tool_input": {"file_path": "/r/a.rs"}}}),
        );
    });

    assert!(output.contains("req1") && !output.contains("deny"), "{output}");
}

#[test]
fn a_file_of_the_owners_is_refused_with_what_to_do_next() {
    let output = answered("refused", |host| {
        host.claim_done(Claimed {
            agent: "KIRA".into(),
            id: "req2".into(),
            files: vec!["/r/a.rs".into()],
            waits: Waits::Hook,
            outcome: Err("unsaved edits".into()),
            last: false,
        });

        assert_eq!(host.claims.borrow().refused.len(), 1, "the next claim waits longer");
    });

    assert!(output.contains(r#""permissionDecision":"deny""#), "{output}");
    assert!(output.contains("a.rs (unsaved edits)"), "{output}");
}

/// The path as the agent writes it, from its work dir on, is the file it claimed.
#[test]
fn a_file_marked_done_is_held_no_more() {
    let dir = crate::infra::fixture::temp_dir("claim-done");
    let (htx, _harness) = std::sync::mpsc::channel();
    let mut thread = crate::engine::store::Thread::new("done", "", &dir, vec!["KIRA".into()]);

    thread.id = format!("claims-done-{}", std::process::id());
    thread.save().unwrap();

    let host = test_host(thread.id, htx);
    let done = |file: &str| host.file_done(&json!({"agent": "KIRA", "file": file})).unwrap();

    host.claims
        .borrow_mut()
        .held
        .insert("KIRA".into(), vec![dir.join("a.rs"), dir.join("b.rs")]);

    done("a.rs");
    let one_left = host.claims.borrow().reminder("KIRA", &[]).unwrap();

    done(dir.join("b.rs").to_str().unwrap());

    assert!(one_left.contains("b.rs") && !one_left.contains("a.rs"), "{one_left}");
    assert!(host.claims.borrow().reminder("KIRA", &[]).is_none());
}

/// 1 edit from its hook to its result is 1 step for `> undo`; the next turn starts with 0.
#[test]
fn each_edit_is_kept_for_undo() {
    let dir = crate::infra::fixture::temp_dir("claim-steps");
    let file = dir.join("a.rs");
    let (htx, _harness) = std::sync::mpsc::channel();
    let mut thread = crate::engine::store::Thread::new("steps", "", &dir, vec!["KIRA".into()]);

    thread.id = format!("claims-steps-{}", std::process::id());
    thread.save().unwrap();

    let mut host = test_host(thread.id, htx);

    for (id, text) in [("1", "one\n"), ("2", "two\n")] {
        host.claim("KIRA", id.into(), vec![file.clone()], Waits::Hook);
        host.tell_windows(Some("KIRA"), &edit(id, file.to_str().unwrap()));
        std::fs::write(&file, text).unwrap();
        host.tell_windows(Some("KIRA"), &ended(id, true));
    }

    let mut kept = Steps::default();

    kept.begin(&dir, &[dir.join("none")]);
    std::fs::remove_file(&file).unwrap();
    kept.begin(&dir, std::slice::from_ref(&file));
    std::fs::write(&file, "two\n").unwrap();
    kept.ended(&file);

    let steps = host.take_steps("KIRA");

    assert_eq!(steps.done(), kept.done(), "2 edits in a row are 1 step");
    assert_eq!(host.take_steps("KIRA").done(), []);
}
