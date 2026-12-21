use super::*;
use ratatui::backend::TestBackend;

pub(super) fn view(id: &str) -> View {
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
    view.sync_sequencebars();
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

    view.threads_overlay.list = Some(crate::features::thread_list::ThreadList::new(
        crate::features::thread_list::Mode::Switch,
        Some(id.into()),
        None,
        cards,
    ));

    view
}

pub(super) fn screen(view: &mut View, width: u16, height: u16) -> Vec<String> {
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

/// The agent cards + the tokens box stand right above the prompt, side by side.
#[test]
fn the_chat_tab_has_the_agent_cards_and_the_tokens_above_the_prompt() {
    for (width, height) in [(80, 25), (140, 40), (158, 85)] {
        let mut view = view("layouttest-0001");
        let rows = screen(&mut view, width, height);
        let slots = view.agents.slots.borrow().clone();
        let ada = row_of(&rows, "ada") as u16;
        let input = view.layout.input_rect;

        assert_eq!(slots[0].0, "ada", "{rows:#?}");
        assert!(slots.iter().all(|(_, slot)| slot.y == slots[0].1.y), "1 row of cards");
        assert!(
            view.layout.stream_rect.bottom() <= ada && slots[0].1.bottom() < input.y,
            "{rows:#?}"
        );
        assert!(view.cost_box.rect.x > slots[0].1.right() && view.cost_box.rect.bottom() < input.y);
        assert_eq!(view.layout.stream_rect.x, 0, "0 sidebar");
    }
}

#[test]
fn the_other_tabs_and_short_screens_have_0_agent_cards() {
    for pane in [Pane::Changes, Pane::Merge, Pane::Files, Pane::Code] {
        for width in [120, 220] {
            let mut view = view("layouttest-0002");

            screen(&mut view, width, 40);
            view.set_pane(pane);
            let rows = screen(&mut view, width, 40);

            assert!(view.agents.slots.borrow().is_empty(), "{pane:?} {width}: {rows:#?}");
            assert!(view.cost_box.rect.is_empty(), "0 hidden box takes a click");
            assert!(!view.regions().contains(&Region::Agents), "{pane:?} {width}");
        }
    }

    let mut view = view("layouttest-0002");

    screen(&mut view, 120, 22);

    assert!(view.agents.slots.borrow().is_empty());
}

#[test]
fn the_wide_merge_view_has_the_chat_right_of_it() {
    let mut view = view("layouttest-0003");

    view.set_pane(Pane::Merge);
    screen(&mut view, 240, 40);

    assert!(view.layout.wide_split);
    assert_eq!(view.layout.view_rect.x, 0);
    assert!(view.layout.stream_rect.x > view.layout.view_rect.right());

    screen(&mut view, 150, 40);

    assert!(!view.layout.wide_split, "under SPLIT_MIN: the merge view alone");
}

#[test]
fn a_click_on_the_tokens_box_expands_it_and_the_chat_gives_the_rows() {
    let mut view = view("layouttest-0004");

    screen(&mut view, 158, 85);
    let (compact, stream) = (view.cost_box.rect, view.layout.stream_rect.height);

    click(&mut view, compact.x + 2, usize::from(compact.y) + 1);
    screen(&mut view, 158, 85);
    let expanded = view.cost_box.rect;

    assert!(
        view.cost_box.expanded && expanded.height > compact.height,
        "{expanded:?}"
    );
    assert_eq!(expanded.bottom(), compact.bottom(), "it grows up");
    assert!(view.layout.stream_rect.height < stream);

    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(!view.cost_box.expanded);
}

/// The quick menu's tokens row on another tab: the chat tab, the box expanded.
#[test]
fn the_tokens_command_of_another_tab_goes_to_the_chat() {
    let mut view = view("layouttest-0005");

    view.set_pane(Pane::Files);
    view.menu_action(crate::screens::quick_menu::Action::Command(18));

    assert!(view.panes.pane == Pane::Chat && view.cost_box.expanded);

    // the box out of sight: esc is the tab's
    view.set_pane(Pane::Files);
    screen(&mut view, 120, 40);
    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));

    assert!(view.cost_box.expanded);
}

#[test]
fn a_failed_check_is_right_of_the_prompt_until_a_pass_turns_it_green() {
    let mut view = view("layouttest-0000");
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
    screen(&mut view, 90, 40);

    assert_eq!(view.layout.input_rect.width, 86, "90 columns less 2 on each side");

    check(&mut view, "2", "test result: ok. 12 passed; 0 failed; 0 ignored", false);
    let rows = screen(&mut view, 120, 40);

    assert!(rows[row].contains("✓ cargo test"), "{rows:#?}");
    assert!(rows[row].contains("12 tests passed"), "{rows:#?}");
}

#[test]
fn a_click_on_a_check_opens_its_run_in_the_chat() {
    let mut view = view("layouttest-0000");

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
        view.stream.sections.next,
        Some(super::stream_sections::Scroll::Jump(chat::Hit::Run(
            view.thread.checks[0].key
        ))),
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
                output: "error: this block is too nested\n  --> src/a.rs:4:2".into(),
            },
        });
    }
}

#[test]
fn the_checks_box_is_as_high_as_the_prompt_box_and_opens_upwards() {
    let mut view = view("layouttest-0000");

    fail_checks(
        &mut view,
        &[
            "cargo test",
            "cargo clippy",
            "pnpm lint",
            "pnpm build",
            "just tidy",
            "just perf",
            "cargo fmt --check",
        ],
    );

    let rows = screen(&mut view, 120, 40);
    let bubble = view.layout.input_rect;
    let top = row_of(&rows, " checks   ");

    // a box of 7 rows next to the prompt box of 7 rows: 4 checks, the rest as a count
    assert_eq!(
        bubble.height, 5,
        "the prompt: min. 5 text rows, its title row above them"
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
    assert!(rows[top + 6].contains('▴'), "{rows:#?}");

    // a click on the `more` row: every check, its result below it
    let column = rows[top + 5].chars().position(|symbol| symbol == '+').unwrap() as u16;

    click(&mut view, column, top + 5);
    let rows = screen(&mut view, 120, 40);
    let open_top = row_of(&rows, " checks   ");

    assert_eq!(open_top + 15, top + 6, "{rows:#?}");
    assert!(rows[open_top + 9].contains("✗ just tidy"), "{rows:#?}");
    assert!(
        rows.iter().filter(|row| row.contains("   1 error   ")).count() == 7,
        "{rows:#?}"
    );

    view.key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE));
    let rows = screen(&mut view, 120, 40);

    assert_eq!(row_of(&rows, " checks   "), top, "esc: the box of 7 rows again");
}

#[test]
fn every_part_of_the_screen_has_a_solid_background() {
    let mut view = view("layouttest-0000");
    let mut terminal = ratatui::Terminal::new(TestBackend::new(220, 40)).unwrap();

    terminal.draw(|frame| view.draw(frame)).unwrap();

    let buf = terminal.backend().buffer();
    let input = view.layout.input_rect;
    let bg = |x: u16, y: u16| buf[(x, y)].bg;

    // the bar: the section bg; the chat: the base
    assert_eq!(bg(60, 0), theme::section());
    assert_eq!(bg(100, 10), theme::pal().base);

    // the prompt: a section, its bg the section bg
    assert_eq!(bg(input.x, input.y), theme::section());

    // the wide merge view: the chat column right of it on the section bg
    view.set_pane(Pane::Merge);
    terminal.draw(|frame| view.draw(frame)).unwrap();

    let buf = terminal.backend().buffer();

    assert_eq!(buf[(100, 20)].bg, theme::pal().base);
    assert_eq!(buf[(200, 20)].bg, theme::section());
}

/// A short screen (under `SHORT_ROWS` rows) in the changes, merge and files views: the empty
/// prompt and the checks box take 3 rows, 0 chat under the changes. More rows or
/// the chat view: as before.
#[test]
fn a_short_screen_gives_the_rows_of_the_prompt_and_the_chat_to_the_view() {
    let mut view = view("shorttest-0000");

    fail_checks(&mut view, &["cargo test"]);

    for pane in [Pane::Changes, Pane::Merge, Pane::Files] {
        view.set_pane(pane);
        let rows = screen(&mut view, 120, 40);
        let top = row_of(&rows, " checks   ");

        assert_eq!(view.layout.input_rect.height, 1, "{pane:?}: {rows:#?}");
        assert_eq!(top + 1, usize::from(view.layout.input_rect.y), "{rows:#?}");
        assert!(
            rows[top + 1].contains("✗ cargo test") && rows[top + 2].contains('▴'),
            "{rows:#?}"
        );
    }

    view.set_pane(Pane::Changes);
    let rows = screen(&mut view, 120, 40);

    assert!(view.layout.stream_rect.is_empty(), "0 chat rows: {rows:#?}");

    // text in the prompt: its rows
    view.prompt.input.set_text("1\n2\n3");
    screen(&mut view, 120, 40);

    assert_eq!(view.layout.input_rect.height, 3);

    view.prompt.input.set_text("");

    // the screen gets rows: the prompt of 5 rows, still 0 chat
    let rows = screen(&mut view, 120, 70);

    assert_eq!(view.layout.input_rect.height, 5, "{rows:#?}");
    assert!(view.layout.stream_rect.is_empty(), "{rows:#?}");

    // short again, the chat view: its prompt stays
    view.set_pane(Pane::Chat);
    screen(&mut view, 120, 40);

    assert_eq!(view.layout.input_rect.height, 5);

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("shorttest-0000"));
}

#[test]
fn a_click_on_an_agent_opens_its_menu_right_above_its_name() {
    let mut view = view("layouttest-0009");

    view.agents.roster.push(crate::domain::agents::Agent {
        name: "kit".into(),
        harness: "claude".into(),
        ..Default::default()
    });
    let rows = screen(&mut view, 140, 40);
    let slot = view.agents.slots.borrow()[1].1;
    let name = row_of(&rows, "zed");
    let column = rows[name]
        .find("zed")
        .map(|at| rows[name][..at].chars().count())
        .unwrap();

    click(&mut view, slot.x + 1, name + 1);
    let rows = screen(&mut view, 140, 40);

    assert_eq!(view.region(), Region::Agents);

    // the menu: over its card, its bottom border on the row above the name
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
    click(&mut view, slot.x + 1, name + 1);

    assert_eq!(view.region(), Region::Prompt);
}

#[test]
fn a_click_out_of_the_menu_of_an_agent_closes_it() {
    let mut view = view("layouttest-0010");
    let rows = screen(&mut view, 140, 40);
    let name = row_of(&rows, "ada");

    click(&mut view, 3, name);
    screen(&mut view, 140, 40);
    click(&mut view, 100, 20);

    assert!(view.agents.agents_focus.is_none());
}
