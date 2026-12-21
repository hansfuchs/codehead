use super::*;
use ratatui::crossterm::event::KeyModifiers;

#[path = "prompt_input_command_repos_tests.rs"]
mod repos;

#[path = "prompt_input_command_sizes_tests.rs"]
mod sizes;

#[path = "prompt_input_command_sections_tests.rs"]
mod sections;

#[path = "prompt_input_command_space_tests.rs"]
mod space;

fn key(command: &mut Command, input: &mut TextArea, code: KeyCode) -> bool {
    command.key(KeyEvent::new(code, KeyModifiers::NONE), input)
}

fn item(label: &str, time: u64) -> Item {
    Item {
        label: label.into(),
        insert: label.into(),
        time,
        ..Default::default()
    }
}

fn screen(command: &mut Command, field: &mut TextArea, width: u16, height: u16, input: Rect) -> String {
    let backend = ratatui::backend::TestBackend::new(width, height);
    let mut term = ratatui::Terminal::new(backend).unwrap();

    term.draw(|frame| {
        field.render(frame, input, true);
        command.render(frame, field, frame.area(), input);
    })
    .unwrap();

    let buf = term.backend().buffer().clone();

    (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn fuzzy_like_a_file_picker() {
    let items = vec![
        item("src/app.rs", 5),
        item("src/textarea.rs", 2),
        item("docs/agent-ascii-art.md", 3),
        item("src/theme.rs", 4),
    ];

    // 0 text: by time, the latest last
    assert_eq!(matches(&items, ""), [0, 1, 2, 3]);

    // chars in order, across the path: the best match last
    let order = matches(&items, "txa");

    assert_eq!(order.last().map(|&i| items[i].label.as_str()), Some("src/textarea.rs"));

    let order = matches(&items, "srcth");

    assert_eq!(
        order.iter().map(|&i| items[i].label.as_str()).collect::<Vec<_>>(),
        ["src/theme.rs"]
    );

    // a match in the file name beats a match in the dirs
    let items = vec![item("app/x.rs", 9), item("src/app.rs", 1)];

    assert_eq!(matches(&items, "app").last(), Some(&1));
    assert_eq!(matches(&items, "zzz"), [] as [usize; 0]);
}

#[test]
fn levels_open_filter_insert_and_go_back() {
    let mut input = TextArea::new(false, "");
    let mut command = Command::default();

    input.set_text("see >");
    input.move_end();

    assert_eq!(super::open_level(&input, &mut command), Some(0));

    // typed text filters the 1st level; enter opens the kinds, the text after `>` goes
    input.insert("me");

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (super::open_level(&input, &mut command), input.text().as_str()),
        (Some(1), "see >")
    );

    // esc: 1 level back
    assert!(key(&mut command, &mut input, KeyCode::Esc));
    assert_eq!(super::open_level(&input, &mut command), Some(0));
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(super::menu(Level::Kinds, "thr", &command), [2]);

    // the items come from disk, replaced here
    super::set_test_items(
        Kind::Files,
        vec![item("src/app.rs", 1), item("src/view.rs", 2), item("README.md", 3)],
        &mut command,
    );

    // the latest (last) row is current
    command.settle("");

    assert_eq!(command.cursor[2], 2);
    assert!(key(&mut command, &mut input, KeyCode::Up));
    assert_eq!(command.cursor[2], 1);

    // typed text: fuzzy, the best match current
    for ch in "app".chars() {
        assert!(!key(&mut command, &mut input, KeyCode::Char(ch)));

        input.insert(&ch.to_string());
    }

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(input.text(), "see file \"src/app.rs\" ");
    assert_eq!(super::open_level(&input, &mut command), None);

    // esc on the 1st level: closed for this `>` only
    assert_first_level_escapes(input, command);
}

fn assert_first_level_escapes(mut input: TextArea, mut command: Command) {
    input.set_text(">");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Esc));
    assert_eq!(super::open_level(&input, &mut command), None);
    assert!(!key(&mut command, &mut input, KeyCode::Enter));

    input.insert(" >");

    assert_eq!(super::open_level(&input, &mut command), Some(0));

    // `> ` (a quote), `->`, 0 matching commands: 0 dropdown, keys pass
    input.set_text("> ");
    input.move_end();

    assert_eq!(super::open_level(&input, &mut command), None);

    input.set_text("a->");
    input.move_end();

    assert_eq!(super::open_level(&input, &mut command), None);

    input.set_text(">zz");
    input.move_end();

    assert!(!key(&mut command, &mut input, KeyCode::Enter));
}

#[test]
fn backspace_on_an_empty_filter_goes_back() {
    let mut field = TextArea::new(false, "");
    let mut command = Command::default();

    field.set_text(">");
    field.move_end();

    assert!(key(&mut command, &mut field, KeyCode::Enter));
    assert_eq!(super::open_level(&field, &mut command), Some(1));
    assert!(key(&mut command, &mut field, KeyCode::Backspace));
    assert_eq!(
        (super::open_level(&field, &mut command), field.text().as_str()),
        (Some(0), ">")
    );

    // 1st level: backspace is the input's (removes the `>`)
    assert!(!key(&mut command, &mut field, KeyCode::Backspace));
}

#[test]
fn the_task_screen_offers_issue_a_thread_its_actions() {
    let mut command = Command::default();

    // 0 thread (task screen): 0 branch; `issue` only with a tracker
    assert_eq!(super::menu(Level::Commands, "", &command), [MENTION, SKILLS]);

    command.issues = true;

    assert_eq!(super::menu(Level::Commands, "", &command), [MENTION, SKILLS, ISSUE]);

    // a thread: branch and the thread actions, 0 task-screen command; in their sections' order
    command.can_branch = true;

    assert_eq!(
        super::menu(Level::Commands, "", &command),
        [
            MENTION, SKILLS, BRANCH, HANDOFF, SUB, SPLIT, SEQUENCE, RELOAD, COMPACT, TOKENS, UNDO, SANDBOX
        ]
    );
}

#[test]
fn branch_only_with_a_thread_and_skills_insert_their_name() {
    let mut input = TextArea::new(false, "");
    let mut command = Command {
        can_branch: true,
        ..Command::default()
    };

    // `>tok` enter: the token report action
    input.set_text(">tok");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("", Some(Action::Tokens))
    );

    // `>comp` enter: compact at once; `>spl` enter: `>split ` stays for its task
    input.set_text(">comp");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("", Some(Action::Compact))
    );

    input.set_text(">spl");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!((input.text().as_str(), command.action.take()), (">split ", None));

    // `>su` enter: `>sub ` stays, 0 action (the send starts the sub-thread)
    input.set_text(">su");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!((input.text().as_str(), command.action.take()), (">sub ", None));

    // `>rel` enter: the reload action
    input.set_text(">rel");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("", Some(Action::Reload))
    );

    // `>flow`: the old name still finds the sequence command
    for typed in [">seq", ">flow"] {
        input.set_text(typed);
        input.move_end();

        assert!(key(&mut command, &mut input, KeyCode::Enter));
        assert_eq!(
            (input.text(), command.action.take()),
            (String::new(), Some(Action::Sequence))
        );
    }

    // `>hand` enter: the handoff action
    input.set_text(">hand");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("", Some(Action::Handoff))
    );

    // `>br` enter: the text goes, the host gets the action
    input.set_text("x >br");
    input.move_end();

    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(
        (input.text().as_str(), command.action.take()),
        ("x ", Some(Action::Branch))
    );

    // skills: 1 level below the commands, top-down, the 1st row current
    assert_skill_insertion(input, command);
}

fn assert_skill_insertion(mut input: TextArea, mut command: Command) {
    input.set_text(">");
    input.move_end();

    assert_eq!(super::open_level(&input, &mut command), Some(0));

    let skill = |name: &str, description: &str, i: u64| Item {
        label: name.into(),
        detail: description.into(),
        insert: format!("/{name}"),
        time: i,
        info: description.into(),
        ..Default::default()
    };

    super::set_test_items(
        Kind::Skills,
        vec![
            skill("antislop", "Detect and fix AI writing patterns in text.", 0),
            skill("tmux", "Use the tmux CLI to manage sessions.", 1),
            skill("xlsx", "Spreadsheet files.", 2),
        ],
        &mut command,
    );

    assert_eq!((command.settle(""), command.cursor[1]), (3, 0));

    // room above the commands' sections for the skills and their description box
    let area = screen(&mut command, &mut input, 100, 40, Rect::new(0, 34, 100, 4));

    // name + description in the row, the full description of the current row in a box above
    assert!(
        area.contains("┌ skills ") && area.contains("tmux  Use the tmux CLI to manage sessions."),
        "{area}"
    );
    assert!(
        area.contains("┌ antislop ") && area.contains("│ Detect and fix AI writing patterns in text."),
        "{area}"
    );

    // typed text: the name first, a match in the description too; the best on top
    input.insert("spread");

    assert_eq!(command.settle("spread"), 1);
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(input.text(), "/xlsx ");
}

#[test]
fn files_notes_artifacts_from_disk() {
    let dir = std::env::temp_dir().join(format!("codehead-cmd-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::create_dir_all(dir.join("node_modules")).unwrap();
    std::fs::write(dir.join("sub/a.md"), "a").unwrap();
    std::fs::write(dir.join("b.txt"), "b").unwrap();
    std::fs::write(dir.join("node_modules/c.js"), "c").unwrap();

    // 0 git: the files below the dir, relative
    let mut paths: Vec<String> = files(&dir).into_iter().map(|item| item.insert).collect();

    paths.sort();

    assert_eq!(paths, ["b.txt", "sub/a.md"]);

    // notes: .md files, shown relative, inserted as the full path
    let notes = notes(&dir);

    assert_eq!(notes.len(), 1);
    assert_eq!(
        (notes[0].label.as_str(), notes[0].insert.as_str()),
        ("sub/a.md", dir.join("sub/a.md").display().to_string().as_str())
    );

    // artifacts: urls in transcripts, 1 row per url, 0 share key
    std::fs::create_dir_all(dir.join("-Users-me-app")).unwrap();
    std::fs::write(
        dir.join("-Users-me-app/s.jsonl"),
        "{\"t\":\"see https://claude.ai/artifact/DsbWsZWkLy5uQJbKuyXwue?sk=abc and https://claude.ai/code/artifact/683e1f81-0b14-4581-9bd1-d1f9a90b6eb5\"}\n{\"t\":\"https://claude.ai/artifact/DsbWsZWkLy5uQJbKuyXwue\"}",
    )
    .unwrap();
    let mut urls: Vec<String> = scan_artifacts(&dir).into_iter().map(|item| item.insert).collect();

    urls.sort();

    assert_eq!(
        urls,
        [
            "https://claude.ai/artifact/DsbWsZWkLy5uQJbKuyXwue",
            "https://claude.ai/code/artifact/683e1f81-0b14-4581-9bd1-d1f9a90b6eb5"
        ]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn artifact_labels_use_titles_and_insert_urls() {
    let first = "https://claude.ai/artifact/first12345";
    let second = "https://claude.ai/code/artifact/second12345";
    let third = "https://claude.ai/artifact/third12345";
    let mut titles = HashMap::new();
    let nested = serde_json::json!({"message": {"content": [{"text": serde_json::json!({
        "description": format!("[Search field design]({first}?sk=secret) [https://claude.ai/artifact/third12345]({third})")
    }).to_string()}, {"title": "Release dashboard", "url": second}]}});

    transcript_titles(&nested, &mut titles, 0);

    assert_eq!(titles.get(first).map(String::as_str), Some("Search field design"));
    assert_eq!(titles.get(second).map(String::as_str), Some("Release dashboard"));
    assert!(!titles.contains_key(third));

    let mut command = Command::default();
    let mut input = TextArea::new(false, "");

    input.set_text(">");
    input.move_end();
    key(&mut command, &mut input, KeyCode::Enter);
    super::set_test_items(
        Kind::Artifacts,
        vec![Item {
            label: titles[first].clone(),
            insert: first.into(),
            ..Default::default()
        }],
        &mut command,
    );
    let screen = screen(&mut command, &mut input, 100, 30, Rect::new(0, 24, 100, 4));

    assert!(screen.contains("Search field design"), "{screen}");
    assert!(!screen.contains("claude.ai/"), "{screen}");
    assert!(key(&mut command, &mut input, KeyCode::Enter));
    assert_eq!(input.text(), format!("artifact \"{first}\" "));
}

#[test]
fn artifact_page_titles_skip_generic_or_blocked_pages() {
    assert_eq!(
        page_title("<title>Search &amp; filters - Claude</title>"),
        Some("Search & filters".into())
    );
    assert_eq!(page_title("<title>Claude Artifact</title>"), None);
    assert_eq!(page_title("<title>Just a moment...</title>"), None);
}

#[test]
fn dropdowns_stay_above_the_prompt_box() {
    let mut field = TextArea::new(false, "");
    let mut command = Command::default();

    // a prompt of 3 rows, the `>` on its last row
    field.set_text("line 1\nline 2\nx >");
    field.move_end();
    key(&mut command, &mut field, KeyCode::Enter);
    super::set_test_items(
        Kind::Files,
        (0..30).map(|i| item(&format!("src/file-{i:02}.rs"), i)).collect(),
        &mut command,
    );
    let input = Rect::new(0, 20, 100, 5);
    let all = screen(&mut command, &mut field, 100, 30, input);

    for label in ["┌ context ", "┌ mention ", "┌ mention › files "] {
        assert!(all.contains(label), "{label}:\n{all}");
    }

    // 30 files, 10 in view: the latest at the bottom, ▲ (rows above), 0 ▼
    assert!(
        all.contains("file-29") && all.contains("file-20") && !all.contains("file-19"),
        "{all}"
    );
    assert!(all.contains('▲') && !all.contains('▼'), "{all}");

    // 3 dropdowns, left to right, all above the prompt box (its 3 rows stay in view)
    assert_eq!(command.areas.len(), 3);
    assert!(
        command.areas[0].right() <= command.areas[1].x && command.areas[1].right() <= command.areas[2].x,
        "{:?}",
        command.areas
    );
    assert!(
        command.areas.iter().all(|area| area.bottom() <= input.y),
        "{:?}",
        command.areas
    );
    assert!(
        all.contains("line 1") && all.contains("line 2") && all.contains("x >"),
        "{all}"
    );

    // narrow screen (0 room beside): the files go above the 2 menus, not over them or the prompt
    assert_narrow_dropdowns(field, command);
}

fn assert_narrow_dropdowns(mut field: TextArea, mut command: Command) {
    let input = Rect::new(0, 20, 60, 5);
    let all = screen(&mut command, &mut field, 60, 30, input);

    let [commands, kinds, files] = command.areas[..] else {
        panic!("{:?}", command.areas)
    };

    assert!(
        files.bottom() <= commands.y.min(kinds.y) && files.right() <= 60,
        "{:?}",
        command.areas
    );
    assert!(
        !files.intersects(commands) && !files.intersects(kinds) && kinds.bottom() <= input.y,
        "{:?}",
        command.areas
    );
    assert!(
        all.contains("┌ context ") && all.contains("┌ mention ") && all.contains("x >"),
        "{all}"
    );

    // the prompt box at the top (more room below): right below the row of the `>`
    let input = Rect::new(0, 1, 100, 3);

    field.set_text(">");
    field.move_end();
    screen(&mut command, &mut field, 100, 30, input);

    let trigger = field.screen_pos(crate::ui::textarea::Pos { row: 0, col: 0 }).unwrap();

    assert_eq!(
        (command.areas[0].x, command.areas[0].y),
        (trigger.x, trigger.y + 1),
        "{:?}",
        command.areas
    );
}

#[test]
fn a_mention_is_quoted_after_its_kind_once() {
    let mut input = TextArea::new(false, "");

    let text = |input: &mut TextArea, before: &str| {
        input.set_text(&format!("{before}>"));
        input.move_end();
        let at = crate::ui::textarea::Pos {
            row: 0,
            col: before.chars().count(),
        };

        format!(
            "{before}{}",
            super::mention_text(input, at, Kind::Branches, "perf/test")
        )
    };

    assert_eq!(text(&mut input, "rebase on "), "rebase on branch \"perf/test\"");
    assert_eq!(
        text(&mut input, "rebase on the branch "),
        "rebase on the branch \"perf/test\""
    );
    assert_eq!(text(&mut input, "rebase on Branch"), "rebase on Branch \"perf/test\"");
    assert_eq!(text(&mut input, "both branches "), "both branches \"perf/test\"");
    assert_eq!(text(&mut input, "branch \""), "branch \"perf/test\"");
    assert_eq!(text(&mut input, "the subbranch "), "the subbranch branch \"perf/test\"");
    assert_eq!(text(&mut input, ""), "branch \"perf/test\"");

    // skills: as they are
    input.set_text(">");

    assert_eq!(
        super::mention_text(&input, crate::ui::textarea::Pos::default(), Kind::Skills, "/review"),
        "/review"
    );
}

#[test]
fn the_send_key_on_an_action_runs_it_instead_of_sending_the_text() {
    let mut input = TextArea::new(false, "");
    let mut command = Command {
        can_branch: true,
        ..Default::default()
    };

    input.set_text(">undo");
    input.move_end();
    super::open_level(&input, &mut command);

    assert!(command.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL), &mut input));
    assert_eq!((command.action, input.text().as_str()), (Some(Action::Undo), ""));

    // `>sub`: a task follows, the send key passes
    input.set_text(">sub");
    input.move_end();
    super::open_level(&input, &mut command);

    assert!(!command.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SUPER), &mut input));
}

/// `>mention issues`: the open GitHub issues, `#number title`, the body in the box above them.
#[test]
fn issues_list_as_number_and_title_with_the_body() {
    let json = r#"[
        {"number": 12, "title": "webhook retries forever", "body": "410 Gone", "updatedAt": "2026-11-20T10:00:00Z"},
        {"number": 7, "title": "older one", "body": "", "updatedAt": "2026-11-01T10:00:00Z"}
    ]"#;
    let items = super::sources::issue_items(json);

    assert_eq!(items.len(), 2);
    assert_eq!(items[1].label, "#12 webhook retries forever", "the newest update last");
    assert_eq!(items[1].insert, "#12 webhook retries forever");
    assert_eq!(items[1].info, "410 Gone");
}
