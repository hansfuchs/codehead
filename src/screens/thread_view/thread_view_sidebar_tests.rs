use super::*;
use ratatui::backend::TestBackend;

fn view(id: &str) -> View {
    let (tx, _rx) = crate::infra::bus::channel();
    let mut view = View::new(id, Path::new("/"), "t", tx);

    view.agents.members = vec!["ada".into(), "zed".into()];
    view.agents.roster = ["ada", "zed"]
        .iter()
        .map(|name| crate::domain::agents::Agent {
            name: (*name).into(),
            harness: "claude".into(),
            ..Default::default()
        })
        .collect();
    view.sync_order();
    view.agents.spawns.clear();
    view.sync_flowbars();
    let cards = (0..9)
        .map(|i| crate::ui::thread_card::Card {
            id: if i == 0 {
                id.to_string()
            } else {
                format!("other-000{i}")
            },
            title: format!("title {i}"),
            ..Default::default()
        })
        .collect();

    view.sidebar.list = Some(crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some(id.into()),
        None,
        cards,
    ));

    view
}

fn screen(view: &mut View, width: u16, height: u16) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();
    let buf = term.backend().buffer().clone();

    (0..height)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol().to_string()).collect::<String>())
        .collect()
}

fn row_of(rows: &[String], needle: &str) -> usize {
    rows.iter()
        .position(|row| row.contains(needle))
        .unwrap_or_else(|| panic!("0 row with {needle}: {rows:#?}"))
}

fn click(view: &mut View, column: u16, row: usize) {
    view.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column,
        row: row as u16,
        modifiers: KeyModifiers::NONE,
    });
}

/// A check of ada: `cargo test`, OUTPUT its result (FAILED: the tool's error flag).
fn check(view: &mut View, id: &str, output: &str, failed: bool) {
    view.thread.push(&store::Event {
        ts: 2,
        agent: Some("ada".into()),
        kind: store::Kind::Tool {
            id: id.into(),
            name: "Bash".into(),
            input: json!({"command": "cargo test"}),
        },
    });
    view.thread.push(&store::Event {
        ts: 3,
        agent: Some("ada".into()),
        kind: store::Kind::ToolResult {
            id: id.into(),
            ok: !failed,
            output: output.into(),
        },
    });
}

#[test]
fn a_wide_chat_view_has_the_sidebar_and_0_header() {
    let mut view = view("sidebartest-0000");
    let rows = screen(&mut view, 140, 40);
    let threads = row_of(&rows, " threads   ");
    let agents = row_of(&rows, " agents   ");
    let tokens = row_of(&rows, " tokens   ");

    assert!(threads < agents && agents < tokens, "{rows:#?}");

    // the threads as the menu's: the filter, the tabs, the cards, the count of hidden cards
    assert!(rows[threads + 1].contains("› filter threads"), "{rows:#?}");
    assert!(
        rows[threads + 5].contains("status") && rows[threads + 5].contains("shipped"),
        "{rows:#?}"
    );
    assert!(rows[threads + 5].contains("0↑ · 5↓"), "{rows:#?}");

    // rows, not cards: 1 empty row between 2 threads, 0 rule, 0 side borders
    // 1 empty row inside the list's top, then the 1st row's gap
    assert!(
        rows[threads + 6].chars().take(52).all(|symbol| symbol == ' ')
            && rows[threads + 7].chars().take(52).all(|symbol| symbol == ' '),
        "{rows:#?}"
    );
    assert!(
        rows[threads + 10].chars().take(52).all(|symbol| symbol == ' ') && !rows[threads + 8].contains('│'),
        "{rows:#?}"
    );
    assert!(
        rows[threads + 8].contains("title 0") && rows[threads + 11].contains("title 1"),
        "{rows:#?}"
    );
    assert!(
        rows[agents + 1].chars().take(52).all(|symbol| symbol == ' '),
        "1 empty row below the agents title: {rows:#?}"
    );

    // the cards in a column: ada above zed; 0 divider right of the sidebar, 1 empty column
    let (ada, zed) = (row_of(&rows, "ada"), row_of(&rows, "zed"));

    assert!(agents < ada && ada < zed && zed < tokens, "{rows:#?}");
    assert_eq!(rows[5].chars().nth(52), Some(' '), "{}", rows[5]);
    assert_eq!(view.agents.slots.borrow().len(), 2);

    // the chat right of the sidebar, down to the prompt (0 header rows)
    assert_eq!(view.layout.stream_rect.x, 53);
    assert_eq!(view.layout.input_rect.x, 55);
    assert!(
        view.layout.stream_rect.bottom() + 3 >= view.layout.input_rect.y,
        "{:?} {:?}",
        view.layout.stream_rect,
        view.layout.input_rect
    );
}

#[test]
fn a_small_screen_has_the_header_and_0_sidebar() {
    for (width, height) in [(120, 40), (140, 28)] {
        let mut view = view("sidebartest-0000");
        let rows = screen(&mut view, width, height);

        assert!(!rows.iter().any(|row| row.contains(" threads   ")), "{rows:#?}");
        assert_eq!(view.layout.stream_rect.x, 0);

        // the cards side by side above the prompt
        let ada = row_of(&rows, "ada");

        assert!(rows[ada].contains("zed"), "{rows:#?}");
        assert!(view.layout.stream_rect.bottom() + 5 < view.layout.input_rect.y);
    }
}

#[test]
fn a_click_on_a_thread_of_the_sidebar_opens_it() {
    let mut view = view("sidebartest-0000");
    let rows = screen(&mut view, 140, 40);

    click(&mut view, 10, row_of(&rows, "title 0"));

    assert!(!view.mouse_exit, "the open thread: 0 switch");
    assert!(view.sidebar.keys, "a click on the list: its keys");

    click(&mut view, 10, row_of(&rows, "title 2"));

    assert!(view.mouse_exit);
    assert!(matches!(&view.exit, Exit::Open { id, .. } if id == "other-0002"));
}

#[test]
fn the_sidebar_threads_take_the_keys_after_a_click_until_esc() {
    let mut view = view("sidebartest-0000");
    let rows = screen(&mut view, 140, 40);
    let key = |code| KeyEvent::new(code, KeyModifiers::NONE);

    // 0 click: the keys are the prompt's
    view.key(key(KeyCode::Char('x')));

    assert_eq!(view.prompt.input.text(), "x");

    click(&mut view, 10, row_of(&rows, "title 0"));

    for letter in "title 3".chars() {
        view.key(key(KeyCode::Char(letter)));
    }

    let rows = screen(&mut view, 140, 40);

    assert_eq!(view.prompt.input.text(), "x", "the list has the keys");
    assert!(rows.iter().any(|row| row.contains("› title 3")), "{rows:#?}");
    assert!(!rows.iter().any(|row| row.contains("title 2")), "{rows:#?}");
    assert!(view.key(key(KeyCode::Enter)), "enter opens the card");
    assert!(matches!(&view.exit, Exit::Open { id, .. } if id == "other-0003"));

    // esc out of the filter, esc out of the list: the prompt again
    view.key(key(KeyCode::Esc));
    view.key(key(KeyCode::Esc));
    view.key(key(KeyCode::Esc));
    view.key(key(KeyCode::Char('y')));

    assert!(!view.sidebar.keys);
    assert_eq!(view.prompt.input.text(), "xy");
}

#[test]
fn the_wide_merge_view_has_the_chat_right() {
    let mut view = view("sidebartest-0000");

    // the chat view first: its sidebar must go with the view
    screen(&mut view, 220, 40);
    view.set_pane(Pane::Merge);
    let rows = screen(&mut view, 220, 40);

    assert!(!view.sidebar.shown());
    assert!(!rows.iter().any(|row| row.contains(" threads   ")), "{rows:#?}");

    assert_eq!(rows[5].chars().nth(132), Some(' '), "{}", rows[5]);
    assert!(view.layout.wide_split);
    assert!(view.layout.view_rect.right() <= 132, "{:?}", view.layout.view_rect);
    assert_eq!(view.layout.stream_rect.x, 133);

    screen(&mut view, 150, 40);

    assert!(!view.layout.wide_split);
    assert_eq!(view.layout.view_rect.x, 0);
}

#[test]
fn a_failed_check_is_right_of_the_prompt_until_a_pass_turns_it_green() {
    let mut view = view("sidebartest-0000");
    let rows = screen(&mut view, 120, 40);
    let full = view.layout.input_rect.width;

    assert!(!rows.iter().any(|row| row.contains("✗ cargo test")), "{rows:#?}");

    check(
        &mut view,
        "1",
        "test result: FAILED. 10 passed; 2 failed; 0 ignored",
        true,
    );
    let rows = screen(&mut view, 120, 40);
    let row = row_of(&rows, "✗ cargo test");

    assert!(rows[row].contains("2 of 12 tests failed"), "{rows:#?}");
    assert_eq!(row, usize::from(view.layout.input_rect.y), "next to the input");
    assert!(view.layout.input_rect.width < full);

    // a thin screen: the prompt at full width, 0 pane
    let thin = screen(&mut view, 90, 40);

    assert!(!thin.iter().any(|row| row.contains("✗ cargo test")), "{thin:#?}");

    check(&mut view, "2", "test result: ok. 12 passed; 0 failed; 0 ignored", false);
    let rows = screen(&mut view, 120, 40);

    assert!(rows[row].contains("✓ cargo test"), "{rows:#?}");
    assert!(rows[row].contains("12 tests passed"), "{rows:#?}");
}

#[test]
fn a_click_on_a_check_opens_its_run_in_the_chat() {
    let mut view = view("sidebartest-0000");

    check(
        &mut view,
        "1",
        "test result: FAILED. 10 passed; 2 failed; 0 ignored",
        true,
    );
    view.set_pane(Pane::Files);
    let rows = screen(&mut view, 120, 40);
    let row = row_of(&rows, "✗ cargo test");
    let column = rows[row].chars().position(|symbol| symbol == '✗').unwrap() as u16;

    click(&mut view, column + 3, row);

    assert_eq!(view.panes.pane, Pane::Chat);
    assert!(view.stream.open.contains(&view.thread.checks[0].key));
    assert_eq!(view.find_to, Some(view.thread.checks[0].item));
    assert_eq!(
        view.stream.to_section,
        Some((chat::Hit::Run(view.thread.checks[0].key), 0)),
        "the scroll of an opened section"
    );
}

/// 1 failed Bash run per command: the checks of the thread.
fn fail_checks(view: &mut View, commands: &[&str]) {
    for (i, command) in commands.iter().enumerate() {
        view.thread.push(&store::Event {
            ts: 2,
            agent: Some("ada".into()),
            kind: store::Kind::Tool {
                id: format!("c{i}"),
                name: "Bash".into(),
                input: json!({"command": command}),
            },
        });
        view.thread.push(&store::Event {
            ts: 3,
            agent: Some("ada".into()),
            kind: store::Kind::ToolResult {
                id: format!("c{i}"),
                ok: false,
                output: "error: 2 errors".into(),
            },
        });
    }
}

#[test]
fn the_checks_box_is_as_high_as_the_prompt_box_and_opens_upwards() {
    let mut view = view("sidebartest-0000");

    fail_checks(
        &mut view,
        &[
            "cargo test",
            "cargo clippy",
            "pnpm lint",
            "pnpm build",
            "just tidy",
            "just perf",
            "cargo fmt",
        ],
    );

    let rows = screen(&mut view, 120, 40);
    let bubble = view.layout.input_rect;
    let top = row_of(&rows, "┌ checks ");

    // a box of 7 rows next to the prompt box of 7 rows: 4 checks, the rest as a count
    assert_eq!(
        bubble.height, 5,
        "the prompt: min. 5 text rows, its borders around them"
    );
    assert_eq!(top + 1, usize::from(bubble.y), "{rows:#?}");
    assert!(rows[top].contains("7 ✗"), "{rows:#?}");
    assert!(
        rows[top + 1].contains("✗ cargo test") && rows[top + 2].contains("✗ cargo clippy"),
        "{rows:#?}"
    );
    assert!(
        rows[top + 5].contains("+ 3 ✗") && rows[top + 5].contains("more"),
        "{rows:#?}"
    );
    assert!(rows[top + 6].contains('└') && rows[top + 6].contains('▴'), "{rows:#?}");

    // a click on the `more` row: every check, its result below it
    let column = rows[top + 5].chars().position(|symbol| symbol == '+').unwrap() as u16;

    click(&mut view, column, top + 5);
    let rows = screen(&mut view, 120, 40);
    let open_top = row_of(&rows, "┌ checks ");

    assert_eq!(open_top + 15, top + 6, "{rows:#?}");
    assert!(rows[open_top + 9].contains("✗ just tidy"), "{rows:#?}");
    assert!(
        rows.iter().filter(|row| row.contains("│   1 error")).count() == 7,
        "{rows:#?}"
    );

    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let rows = screen(&mut view, 120, 40);

    assert_eq!(row_of(&rows, "┌ checks "), top, "esc: the box of 7 rows again");
}

#[test]
fn every_part_of_the_screen_has_a_solid_background() {
    let mut view = view("sidebartest-0000");
    let mut terminal = ratatui::Terminal::new(TestBackend::new(220, 40)).unwrap();

    terminal.draw(|frame| view.draw(frame)).unwrap();

    let buf = terminal.backend().buffer();
    let input = view.layout.input_rect;
    let bg = |x: u16, y: u16| buf[(x, y)].bg;

    // the bar and the sidebar: the section bg; the chat right of them: the base
    assert_eq!(bg(0, 0), theme::section());
    assert_eq!(bg(10, 20), theme::section());
    assert_eq!(bg(100, 20), theme::pal().base);

    // the prompt: 0 bg of its own
    assert_eq!(bg(input.x, input.y), theme::pal().base);

    // the wide merge view: the chat column right of it on the section bg
    view.set_pane(Pane::Merge);
    terminal.draw(|frame| view.draw(frame)).unwrap();

    let buf = terminal.backend().buffer();

    assert_eq!(buf[(40, 20)].bg, theme::pal().base);
    assert_eq!(buf[(180, 20)].bg, theme::section());
}

/// A short screen (under `SHORT_ROWS` rows) in the changes, merge and files views: the empty
/// prompt and the checks box take 3 rows, the chat under the changes is folded. More rows or
/// the chat view: as before.
#[test]
fn a_short_screen_gives_the_rows_of_the_prompt_and_the_chat_to_the_view() {
    let mut view = view("shorttest-0000");

    fail_checks(&mut view, &["cargo test"]);

    for pane in [Pane::Changes, Pane::Merge, Pane::Files] {
        view.set_pane(pane);
        let rows = screen(&mut view, 120, 40);
        let top = row_of(&rows, "┌ checks ");

        assert_eq!(view.layout.input_rect.height, 1, "{pane:?}: {rows:#?}");
        assert_eq!(top + 1, usize::from(view.layout.input_rect.y), "{rows:#?}");
        assert!(
            rows[top + 1].contains("✗ cargo test") && rows[top + 2].contains('└'),
            "{rows:#?}"
        );
    }

    view.set_pane(Pane::Changes);
    let rows = screen(&mut view, 120, 40);

    assert!(rows.iter().any(|row| row.contains("▸ chat · t: open")), "{rows:#?}");

    // text in the prompt: its rows
    view.prompt.input.set_text("1\n2\n3");
    screen(&mut view, 120, 40);

    assert_eq!(view.layout.input_rect.height, 3);

    view.prompt.input.set_text("");

    // the screen gets rows: the prompt of 5 rows, the chat open
    let rows = screen(&mut view, 120, 70);

    assert_eq!(view.layout.input_rect.height, 5, "{rows:#?}");
    assert!(rows.iter().any(|row| row.contains("▾ chat · t: fold")), "{rows:#?}");

    // short again, the chat view: its prompt stays
    view.set_pane(Pane::Chat);
    screen(&mut view, 120, 40);

    assert_eq!(view.layout.input_rect.height, 5);

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("shorttest-0000"));
}

#[test]
fn the_expanded_tokens_box_of_the_sidebar_stays_on_the_screen() {
    let mut view = view("side-cost");
    let rows = screen(&mut view, 158, 85);

    row_of(&rows, "tokens");
    view.cost_box.expanded = true;

    screen(&mut view, 158, 85);

    assert!(view.cost_box.rect.bottom() <= 85, "{:?}", view.cost_box.rect);
}

/// The expanded tokens box of the sidebar: its section grows up (the thread list gives the
/// rows), its last rows stay in their rows, 0 box over the chat.
#[test]
fn the_tokens_box_of_the_sidebar_grows_in_its_section_on_a_click() {
    let mut view = view("side-cost-rows");
    let rows = screen(&mut view, 158, 85);
    let (compact, list) = (view.cost_box.rect, view.sidebar.list_rect());

    assert_eq!(compact.bottom(), 84, "{compact:?}");
    assert!(rows[84].chars().take(52).all(|cell| cell == ' '), "{}", rows[84]);

    view.cost_box.expanded = true;

    let rows = screen(&mut view, 158, 85);
    let expanded = view.cost_box.rect;

    assert_eq!((expanded.bottom(), expanded.width), (84, compact.width), "{expanded:?}");
    assert!(expanded.height > compact.height, "{expanded:?}");
    assert!(view.sidebar.list_rect().height < list.height, "the list gives the rows");
    assert!(rows.iter().all(|row| !row.contains("click: close")), "{rows:#?}");
}

fn buffer(view: &mut View, width: u16, height: u16) -> ratatui::buffer::Buffer {
    let mut term = Terminal::new(TestBackend::new(width, height)).unwrap();

    term.draw(|frame| view.draw(frame)).unwrap();

    term.backend().buffer().clone()
}

/// The thread in view: its title and status rows on the accent, the gap above them not.
#[test]
fn the_row_of_the_thread_in_view_is_on_the_accent() {
    let mut view = view("side-here");
    let rows = screen(&mut view, 140, 40);
    let title = row_of(&rows, "title 0") as u16;
    let drawn = buffer(&mut view, 140, 40);
    let accent = theme::pal().accent;
    let on_accent = |y: u16| (1..51).all(|x| drawn[(x, y)].bg == accent);

    assert!(on_accent(title) && on_accent(title + 1), "{rows:#?}");
    assert!(!on_accent(title - 1) && !on_accent(title + 2), "{rows:#?}");
    assert_eq!(drawn[(4, title)].fg, theme::pal().on_accent);
}

/// Tab from the prompt (the last region): round to the 1st one, the thread list (↓ moves its
/// cursor); shift+tab: the prompt again.
#[test]
fn tab_walks_to_the_thread_list_and_back() {
    let mut view = view("side-tab");
    let press = |view: &mut View, code: KeyCode| view.key(KeyEvent::new(code, KeyModifiers::NONE));

    screen(&mut view, 140, 40);

    assert_eq!(view.region(), Region::Prompt);

    press(&mut view, KeyCode::Tab);

    assert_eq!((view.sidebar.keys, view.region()), (true, Region::Threads));

    press(&mut view, KeyCode::Down);

    assert_eq!(view.sidebar.list.as_ref().unwrap().cursor, 1);

    press(&mut view, KeyCode::BackTab);

    assert_eq!((view.sidebar.keys, view.region()), (false, Region::Prompt));

    // a narrow screen: 0 sidebar, 0 such region
    screen(&mut view, 80, 40);

    assert!(!view.regions().contains(&Region::Threads));
}

#[test]
fn a_click_on_an_agent_of_the_sidebar_opens_its_menu_right_above_its_name() {
    let mut view = view("sidebartest-0009");

    view.agents.roster.push(crate::domain::agents::Agent {
        name: "kit".into(),
        harness: "claude".into(),
        ..Default::default()
    });
    let rows = screen(&mut view, 140, 40);
    let name = row_of(&rows, "zed");
    let column = rows[name]
        .find("zed")
        .map(|at| rows[name][..at].chars().count())
        .unwrap();

    click(&mut view, 3, name + 1);
    let rows = screen(&mut view, 140, 40);

    assert_eq!(view.region(), Region::Agents);

    // the menu: in the sidebar's columns, its bottom border on the row above the name
    let top = row_of(&rows, "@zed");
    let left = rows[top].chars().position(|character| character == '┌').unwrap();

    assert_eq!(left, column, "{rows:#?}");
    assert_eq!(rows[name - 1].chars().nth(column), Some('└'), "{rows:#?}");
    assert!(rows[top + 2].contains("remove"), "{rows:#?}");

    // a click on a row runs it: replace with … opens the picker
    click(&mut view, left as u16 + 3, top + 3);
    let rows = screen(&mut view, 140, 40);

    assert!(rows.iter().any(|row| row.contains("replace @zed with")), "{rows:#?}");

    // a click on the card again: closed
    click(&mut view, 3, name + 1);

    assert_eq!(view.region(), Region::Prompt);
}

#[test]
fn a_click_out_of_the_menu_of_an_agent_closes_it() {
    let mut view = view("sidebartest-0010");
    let rows = screen(&mut view, 140, 40);
    let name = row_of(&rows, "ada");

    click(&mut view, 3, name);
    screen(&mut view, 140, 40);
    click(&mut view, 100, 20);

    assert!(view.agents.agents_focus.is_none());
}
