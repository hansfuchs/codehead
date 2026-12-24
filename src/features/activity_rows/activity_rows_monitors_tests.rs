use super::*;
use ratatui::crossterm::event::{MouseButton, MouseEventKind};
use serde_json::json;

pub(super) fn monitor(id: &str) -> Value {
    json!({"session":"session","agent":"amon","harness":"claude","at":1000,"content":{
        "title":"Monitor","raw_input":{"command":"tail -f smoke.log | grep result","description":"smoke job progress","timeout_ms":30000},
        "raw_output":format!("Monitor started (task {id}, expires in 30m)")}})
}

#[test]
fn monitors_survive_idle_registration_then_expire_or_stop() {
    let row = monitor("watch1");
    let watches = parse(std::slice::from_ref(&row), 2000);

    assert_eq!(watches.len(), 1);
    assert_eq!(watches[0].description, "smoke job progress");
    assert_eq!(watches[0].command, "tail -f smoke.log | grep result");
    assert!(parse(std::slice::from_ref(&row), 31000).is_empty());

    let stop = json!({"session":"session","content":{"title":"TaskStop","raw_input":{"task_id":"watch1"}}});

    assert!(parse(&[row, stop], 2000).is_empty());
    assert!(
        parse(
            &[json!({"content":{"title":"ToolSearch","raw_input":{"query":"select:Monitor"}}})],
            2000
        )
        .is_empty()
    );
}

/// A sub-thread's host: a Monitor of a live agent keeps it from its end; 0 live agent: 0 watch.
#[test]
fn a_thread_host_sees_the_monitors_of_its_live_agents() {
    use crate::engine::store::{self, Event, Kind};
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = store::Thread::new("kid", "x", std::path::Path::new("/tmp"), vec!["ada".into()]);

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let event = |kind| Event {
        ts: crate::engine::now_ms(),
        agent: Some("ada".into()),
        kind,
    };

    store::append(
        &thread.id,
        &event(Kind::Tool {
            id: "c1".into(),
            name: "Monitor".into(),
            input: json!({"command":"gh run watch","description":"CI run"}),
        }),
    )
    .unwrap();
    store::append(
        &thread.id,
        &event(Kind::ToolResult {
            id: "c1".into(),
            output: "Monitor started (task w1, expires in 30m)".into(),
            ok: true,
        }),
    )
    .unwrap();

    assert!(watching(&thread.id, &["ada".into()]));
    assert!(!watching(&thread.id, &[]));

    let _ = store::delete(&thread.id);
}

/// A session resumed in another dir: 2 transcript copies, the end notice only in the newer one (sorted last).
#[test]
fn a_background_task_ends_by_the_newest_transcript_copy() {
    use crate::engine::store::{self, Event, Kind};
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut thread = store::Thread::new("moved", "x", std::path::Path::new("/tmp"), vec!["ada".into()]);

    thread.sessions.insert("ada".into(), "sid-moved".into());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let event = |kind| Event {
        ts: crate::engine::now_ms(),
        agent: Some("ada".into()),
        kind,
    };

    store::append(
        &thread.id,
        &event(Kind::Tool {
            id: "c1".into(),
            name: "Bash".into(),
            input: json!({"command":"run ci","description":"local CI","run_in_background":true}),
        }),
    )
    .unwrap();
    store::append(
        &thread.id,
        &event(Kind::ToolResult {
            id: "c1".into(),
            output: "Command running in background with ID: bg1. Output is being written to: /tmp/bg1.output".into(),
            ok: true,
        }),
    )
    .unwrap();

    // the stale copy: 1st dir by name, 1 h old, 0 notice; the live copy: the end notice
    let root = std::env::temp_dir().join(format!("codehead-moved-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (old, new) = (root.join("-a-codehead-x"), root.join("-b-platform-x"));

    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    let notice = json!({"type":"queue-operation","content":"<task-notification>\n<task-id>bg1</task-id>\n<status>completed</status>\n</task-notification>"});

    std::fs::write(new.join("sid-moved.jsonl"), format!("{notice}\n")).unwrap();
    std::fs::write(old.join("sid-moved.jsonl"), "{\"type\":\"user\"}\n").unwrap();
    let file = std::fs::File::options()
        .write(true)
        .open(old.join("sid-moved.jsonl"))
        .unwrap();

    file.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();

    assert!(watches_at(&thread, &["ada".into()], &root).is_empty());

    // 0 transcript of the session: the watch stays
    thread.sessions.insert("ada".into(), "sid-none".into());

    assert_eq!(watches_at(&thread, &["ada".into()], &root).len(), 1);

    let _ = store::delete(&thread.id);

    std::fs::remove_dir_all(&root).unwrap();
}

/// A notice delivered at once (0 queue): only a `user` line with origin task-notification.
#[test]
fn a_user_line_notice_ends_the_task() {
    let dir = std::env::temp_dir().join(format!("codehead-user-notice-{}", std::process::id()));

    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("t.jsonl");
    let plain = json!({"type":"user","message":{"content":"<task-notification><task-id>fake</task-id><status>completed</status></task-notification>"}});
    let notice = json!({"type":"user","origin":{"kind":"task-notification"},"message":{"content":"<task-notification>\n<task-id>m1</task-id>\n<status>completed</status>\n</task-notification>"}});

    std::fs::write(&path, format!("{plain}\n{notice}\n")).unwrap();

    assert_eq!(completed(path.to_str().unwrap()), HashSet::from(["m1".into()]));

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn codex_process_completion_overrides_stale_input_status() {
    let row = json!({"session":"codex","agent":"paimon","harness":"codex","status":"in_progress","content":{
        "title":"run tests","raw_input":{"type":"commandExecution","processId":"123","status":"inProgress","command":"cargo test"}}});

    assert_eq!(parse(std::slice::from_ref(&row), 2000).len(), 1);

    let mut done = row.clone();

    done["status"] = json!("completed");

    assert!(parse(&[row, done], 2000).is_empty());
}

#[test]
fn claude_background_tasks_register_by_structured_task_id() {
    let row = json!({"session":"claude","content":{"title":"Bash","raw_input":{"command":"run smoke","run_in_background":true},"raw_output":{"task_id":"job1"}}});
    let watches = parse(&[row], 2000);

    assert_eq!(watches.len(), 1);
    assert_eq!(watches[0].id, "job1");
    assert!(watches[0].expires.is_none());

    let row = json!({"session":"claude","content":{"title":"`run smoke`","raw_input":{"command":"run smoke","run_in_background":true},"raw_output":"Command running in background with ID: bg-job. Output is being written to: /tmp/job"}});

    assert_eq!(parse(&[row], 2000)[0].id, "bg-job");
}

#[test]
fn task_notifications_end_only_the_named_task_and_support_incremental_reads() {
    use std::io::Write;
    let dir = std::env::temp_dir().join(format!(
        "codehead-watch-{}-{}",
        std::process::id(),
        (crate::engine::now_ms() / 1000)
    ));

    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("transcript.jsonl");
    let mut file = std::fs::File::create(&path).unwrap();

    writeln!(file, "{}", json!({"type":"assistant","content":"<task-notification><task-id>not-real</task-id><status>completed</status></task-notification>"})).unwrap();

    assert!(completed(path.to_str().unwrap()).is_empty());

    writeln!(file, "{}", json!({"type":"queue-operation","content":"<task-notification><task-id>job1</task-id><status>running</status></task-notification>"})).unwrap();

    assert!(completed(path.to_str().unwrap()).is_empty());

    writeln!(file, "{}", json!({"type":"queue-operation","content":"<task-notification><task-id>job1</task-id><status>completed</status></task-notification>"})).unwrap();

    assert_eq!(completed(path.to_str().unwrap()), HashSet::from(["job1".into()]));
    assert_eq!(completed(path.to_str().unwrap()), HashSet::from(["job1".into()]));

    drop(file);
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn monitor_bar_click_opens_details_and_escape_closes_without_navigation() {
    use ratatui::crossterm::event::KeyModifiers;
    let mut panel = Monitors {
        watches: parse(&[monitor("watch1")], 2000),
        ..Default::default()
    };
    let mut term = ratatui::Terminal::new(ratatui::backend::TestBackend::new(100, 30)).unwrap();

    assert_eq!(panel.rows(100, 20), 1);

    term.draw(|frame| panel.render(frame, Rect::new(0, 24, 100, 1), 0))
        .unwrap();

    assert!(panel.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 1,
        row: 24,
        modifiers: KeyModifiers::NONE
    }));

    // open: the box takes rows above the monitors row (the view's layout gives them)
    let rows = panel.rows(100, 20);

    assert!(rows > 4, "{rows}");

    let area = Rect::new(0, 25 - rows, 100, rows);

    term.draw(|frame| panel.render(frame, area, 1)).unwrap();

    assert!(!panel.popup.area.is_empty() && panel.popup.area.bottom() == 24);

    let buffer = term.backend().buffer();
    let text = buffer
        .content
        .iter()
        .map(ratatui::buffer::Cell::symbol)
        .collect::<String>();

    assert!(text.contains("smoke job progress"));
    assert!(text.contains("tail -f smoke.log"));
    assert!(text.contains("d d: end"));
    assert!(panel.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)));
    assert!(!panel.popup.open);
    assert_eq!(panel.rows(100, 20), 1);
}

/// A background command's `timeout` ends its watch; a Monitor's `timeout_ms` as text counts.
#[test]
fn timeouts_count_as_numbers_or_text() {
    let bash = json!({"session":"s","at":1000,"content":{"title":"Bash","raw_input":{"command":"run ci","run_in_background":true,"timeout":600_000},"raw_output":{"task_id":"b1"}}});
    let mut text = monitor("m1");

    text["content"]["raw_input"]["timeout_ms"] = json!("600000");

    assert_eq!(parse(&[bash], 2000)[0].expires, Some(601_000));
    assert_eq!(parse(&[text], 2000)[0].expires, Some(601_000));
}

fn drawn_box(panel: &mut Monitors, height: u16) -> String {
    crate::ui::test_screen::drawn(100, height, |frame| {
        panel.render(frame, Rect::new(0, 0, 100, height), 0);
    })
    .join("\n")
}

/// Ticks of the open box until its output pane read its file (a thread): 5 s at most.
fn settle_output(panel: &mut Monitors) {
    for _ in 0..500 {
        let source = panel.source();
        if panel.output.tick(source.as_deref()) {
            return;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    panic!("0 output read in 5 s");
}

#[test]
fn a_background_command_registers_its_output_file() {
    let row = json!({"session":"claude","content":{"title":"Bash","raw_input":{"command":"just check","run_in_background":true},
        "raw_output":"Command running in background with ID: b1. Output is being written to: /tmp/claude-1/-a/sid/tasks/b1.output. You will be notified."}});

    assert_eq!(
        parse(&[row], 2000)[0].output.as_deref(),
        Some("/tmp/claude-1/-a/sid/tasks/b1.output")
    );
    assert_eq!(parse(&[monitor("watch1")], 2000)[0].output, None);
}

#[test]
fn the_open_box_shows_the_live_output_and_tab_shows_the_followed_file() {
    use ratatui::crossterm::event::KeyModifiers;
    let dir = std::env::temp_dir().join(format!("codehead-monitor-box-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("w1.output"), "result: 3 passed\n").unwrap();
    std::fs::write(dir.join("smoke.log"), "test a ... ok\ntest b ... running\n").unwrap();

    let mut watches = parse(&[monitor("watch1")], 2000);

    watches[0].output = Some(dir.join("w1.output").display().to_string());
    watches[0].target = Some(dir.join("smoke.log").display().to_string());

    let mut panel = Monitors {
        watches,
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };

    settle_output(&mut panel);

    let rows = panel.rows(100, 30);
    let text = drawn_box(&mut panel, rows);

    assert!(text.contains("task watch1 · amon · claude · expires in"), "{text}");
    assert!(text.contains("target file (tab)"), "{text}");
    assert!(text.contains("tail -f smoke.log | grep result"), "{text}");
    assert!(text.contains("output · 17 B · live"), "{text}");
    assert!(text.contains("result: 3 passed"), "{text}");
    assert!(!text.contains("test b ... running"));

    // tab: what the monitor watches
    assert!(panel.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));

    settle_output(&mut panel);

    let rows = panel.rows(100, 30);
    let text = drawn_box(&mut panel, rows);

    assert!(text.contains("target · "), "{text}");
    assert!(text.contains("test b ... running"), "{text}");
    assert!(!text.contains("result: 3 passed"));

    // another watch selected: its own output again
    assert!(panel.key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)));
    assert!(!panel.output.target);

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_long_method_is_cut_and_a_watch_without_output_says_so() {
    let mut row = monitor("watch1");

    row["content"]["raw_input"]["command"] =
        json!((1..=9).map(|i| format!("echo step {i}")).collect::<Vec<_>>().join("\n"));

    let mut panel = Monitors {
        watches: parse(&[row], 2000),
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let rows = panel.rows(100, 30);
    let text = drawn_box(&mut panel, rows);

    assert!(text.contains("echo step 5"), "{text}");
    assert!(!text.contains("echo step 6"), "{text}");
    assert!(text.contains("… +4 rows"), "{text}");
    assert!(text.contains("output: 0 file of this watch"), "{text}");

    // the keys of the output pane stay in the box
    for code in [KeyCode::PageUp, KeyCode::PageDown, KeyCode::End, KeyCode::Tab] {
        assert!(panel.key(KeyEvent::new(code, ratatui::crossterm::event::KeyModifiers::NONE)));
    }

    assert!(panel.popup.open && !panel.output.target);
}

#[test]
fn a_watch_that_ends_while_selected_stays_until_the_box_closes() {
    let both = parse(&[monitor("watch1"), monitor("watch2")], 2000);
    let mut panel = Monitors {
        watches: both.clone(),
        popup: Popup {
            open: true,
            ..Default::default()
        },
        selected: 1,
        ..Default::default()
    };

    // watch2 (selected) ended, a read brings only watch1
    replace_watches(&mut panel, both[..1].to_vec());

    assert_eq!(panel.watches.len(), 2);
    assert_eq!(panel.watches[panel.selected].id, "watch2");
    assert!(task_line(&panel, &panel.watches[1]).ends_with("· ended"));

    // the selection moves on: the next read drops it
    panel.select(0);
    replace_watches(&mut panel, both[..1].to_vec());

    assert_eq!(panel.watches.len(), 1);
    assert!(panel.finished.is_empty());

    // a closed box keeps 0 ended watch
    panel.popup.open = false;
    replace_watches(&mut panel, Vec::new());

    assert!(panel.watches.is_empty());
}

/// Ticks the output pane (with its switch to the target) until its text changed: 5 s at most.
fn settle_switch(panel: &mut Monitors) {
    for _ in 0..500 {
        if tick_output(panel) {
            return;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    panic!("0 output read in 5 s");
}

#[test]
fn a_watch_with_empty_output_shows_its_target_until_tab() {
    use ratatui::crossterm::event::KeyModifiers;
    let dir = std::env::temp_dir().join(format!("codehead-monitor-switch-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b1.output"), "").unwrap();
    std::fs::write(dir.join("ci.log"), "▶ check (manager) / test:unit:1\n").unwrap();

    let mut watches = parse(&[monitor("watch1")], 2000);

    watches[0].output = Some(dir.join("b1.output").display().to_string());
    watches[0].target = Some(dir.join("ci.log").display().to_string());

    let mut panel = Monitors {
        watches,
        popup: Popup {
            open: true,
            ..Default::default()
        },
        ..Default::default()
    };

    settle_switch(&mut panel);
    settle_switch(&mut panel);

    let rows = panel.rows(100, 30);
    let text = drawn_box(&mut panel, rows);

    assert!(panel.output.target);
    assert!(text.contains("target · "), "{text}");
    assert!(text.contains("test:unit:1"), "{text}");

    // tab: its own output, 0 B, and it stays there
    assert!(panel.key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)));

    settle_switch(&mut panel);

    let rows = panel.rows(100, 30);
    let text = drawn_box(&mut panel, rows);

    assert!(!panel.output.target);
    assert!(text.contains("output · 0 B · live"), "{text}");
    assert!(!text.contains("test:unit:1"), "{text}");

    std::fs::remove_dir_all(dir).unwrap();
}

/// A `persistent` Monitor has 0 end in time: it stays until it stops.
#[test]
fn a_persistent_monitor_never_expires() {
    let mut row = monitor("m1");

    row["content"]["raw_input"]["persistent"] = json!(true);

    let watches = parse(&[row], 1_000_000_000);

    assert_eq!(watches.len(), 1);
    assert_eq!(watches[0].expires, None);
}

/// The 1st `d` was for the row above: a click on another row asks again.
#[test]
fn a_click_on_another_watch_disarms_d() {
    let mut panel = Monitors {
        watches: parse(&[monitor("watch1"), monitor("watch2")], 2000),
        popup: Popup {
            open: true,
            area: Rect::new(0, 0, 40, 10),
            ..Default::default()
        },
        armed: true,
        ..Default::default()
    };
    let click = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 2,
        row: 2,
        modifiers: ratatui::crossterm::event::KeyModifiers::NONE,
    };

    select_clicked_monitor(click, &mut panel);

    assert_eq!((panel.selected, panel.armed), (1, false));
}

/// A closed box shows 0 watch that ended while it was open.
#[test]
fn a_tick_with_the_box_closed_drops_the_ended_watch() {
    let mut watches = parse(&[monitor("watch1"), monitor("watch2")], 2000);

    for watch in &mut watches {
        watch.expires = None;
    }

    let mut panel = Monitors {
        finished: HashSet::from([watches[1].key()]),
        watches,
        ..Default::default()
    };

    panel.reader.read_once = true;

    assert!(tick_monitors(&mut panel, "no-thread", &[]));
    assert_eq!(panel.watches.len(), 1);
    assert_eq!(panel.watches[0].id, "watch1");
}
