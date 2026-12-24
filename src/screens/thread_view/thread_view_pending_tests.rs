use super::super::*;
use super::*;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let _ = std::fs::remove_dir_all(store::thread_dir(id));

    std::fs::create_dir_all(store::thread_dir(id)).unwrap();
    View::new(id, Path::new("/tmp"), "t", tx)
}

fn log(id: &str, text: &str) {
    let kind = store::Kind::Prompt {
        from: "owner".into(),
        to: vec!["ada".into()],
        text: text.into(),
    };

    store::append(id, &store::Event::new(None, kind)).unwrap();
}

#[test]
fn a_log_line_ends_only_its_own_message() {
    let mut view = view("pendingtest-prefix");

    view.send_prompt("fix");
    view.send_prompt("fix the lint");
    view.send_prompt("fix the lint");
    log("pendingtest-prefix", "fix the lint");
    view.read();

    let left: Vec<&str> = view.prompt.pending.iter().map(|sent| sent.text.as_str()).collect();

    assert_eq!(left, ["fix", "fix the lint"]);
}

/// "continue" of an hour ago is not the "continue" the log never got.
#[test]
fn an_unlogged_message_comes_back_though_an_older_one_reads_the_same() {
    let sent = Pending::new("continue").draft();
    let now = crate::engine::now_ms();

    assert_eq!(
        never_logged(&sent, &[(now - 3_600_000, "continue"), (now, "continue then")]).as_deref(),
        Some("continue")
    );
    assert_eq!(never_logged(&sent, &[(now, "continue")]), None);
    assert_eq!(never_logged(&json!("continue"), &[(1, "continue")]), None);
}

#[test]
fn a_failed_send_gives_back_the_shell_output_and_the_sequence_reply() {
    let mut view = view("pendingtest-failed");

    view.shell_state.shell_ctx = vec!["$ cargo test".into()];
    view.agents.reply_to = Some("ada".into());
    view.prompt.input.set_text("why?");
    view.submit();

    assert_eq!(view.shell_state.shell_ctx.len(), 0);

    view.send_failed(false, "0 host");

    assert_eq!(view.prompt.input.text(), "why?");
    assert_eq!(view.shell_state.shell_ctx, ["$ cargo test"]);
    assert_eq!(view.agents.reply_to.as_deref(), Some("ada"));
}

#[test]
fn a_shell_command_that_ends_after_the_view_left_goes_with_the_next_message() {
    let id = "pendingtest-shell";
    let mut first = view(id);

    log(id, "the task");
    first.run_shell("echo kept".into());
    drop(first);

    let deadline = Instant::now() + Duration::from_secs(10);
    let events = store::thread_dir(id).join("events.jsonl");

    while !std::fs::read_to_string(&events).is_ok_and(|log| log.contains("kept\\n") || log.contains("\"output\"")) {
        assert!(Instant::now() < deadline, "the output never reached the log");

        std::thread::sleep(Duration::from_millis(10));
    }

    let (tx, _rx) = crate::infra::bus::channel();
    let again = View::new(id, Path::new("/tmp"), "t", tx);

    assert!(
        again.shell_state.shell_ctx[0].starts_with("$ echo kept  (exit 0, in /tmp)"),
        "{:?}",
        again.shell_state.shell_ctx
    );
}

#[test]
fn a_paste_goes_to_the_search_that_has_the_keys() {
    let mut view = view("pendingtest-paste");

    view.panes.pane = Pane::Chat;
    view.find.open = true;
    view.find.focus = true;
    view.paste("needle");

    assert_eq!(
        (view.find.input.text().as_str(), view.prompt.input.text().as_str()),
        ("needle", "")
    );
}

#[test]
fn a_paste_into_a_message_of_the_history_is_the_draft() {
    let mut view = view("pendingtest-history");

    view.prompt.history = vec!["old message".into()];
    view.history_step(true);
    view.paste(" and more");

    assert!(
        view.prompt_draft().contains("old message and more"),
        "{}",
        view.prompt_draft()
    );
}

#[test]
fn a_jump_to_an_old_message_waits_for_the_head_of_the_log() {
    let mut view = view("pendingtest-jump");
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(80, 30)).unwrap();
    let old = store::Event::new(
        Some("ada"),
        store::Kind::Text {
            text: "the old one".into(),
        },
    );

    view.panes.pane = Pane::Chat;
    log("pendingtest-jump", "a newer one");
    view.early = Some(Vec::new());
    view.read();
    view.stream.jump = Some(old.ts);

    view.thread.items.iter_mut().for_each(|item| {
        if let chat::Item::Prompt { ts, .. } = item {
            *ts = old.ts + 5_000;
        }
    });

    term.draw(|frame| view.draw(frame)).unwrap();

    assert_eq!((view.stream.jump, view.stream.flash), (Some(old.ts), None));

    view.take_head(std::slice::from_ref(&old));
    term.draw(|frame| view.draw(frame)).unwrap();

    assert_eq!((view.stream.jump, view.stream.flash), (None, Some(0)));
}

/// The rows "sending…" push the stream up: a click still hits the row under it.
#[test]
fn a_click_hits_its_row_while_a_message_is_on_its_way() {
    let mut view = view("pendingtest-click");
    let mut term = Terminal::new(ratatui::backend::TestBackend::new(80, 30)).unwrap();

    view.panes.pane = Pane::Chat;

    for i in 0..40 {
        log("pendingtest-click", &format!("message number {i}"));
    }

    view.read();
    view.send_prompt("one more");
    term.draw(|frame| view.draw(frame)).unwrap();

    let buffer = term.backend().buffer().clone();
    let stream = view.layout.stream_rect;
    let shown = |y: u16| -> String { (stream.x..stream.right()).map(|x| buffer[(x, y)].symbol()).collect() };
    let y = (stream.y + 1..stream.bottom())
        .find(|&y| shown(y).contains("message number"))
        .unwrap();
    let row = view.row_at(y).unwrap();
    let drawn: String = view.stream.drawn.rows[row]
        .line
        .spans
        .iter()
        .map(|span| span.content.as_ref())
        .collect();

    assert_eq!(drawn.trim(), shown(y).trim());
}

#[test]
fn a_selection_counts_wide_characters_as_2_columns() {
    let text = "日本 word";

    assert_eq!(word_at(text, 6), (5, 8));
    assert_eq!(cut_columns(text, 5..9), "word");
    assert_eq!(word_at(text, 1), (0, 2));
}
