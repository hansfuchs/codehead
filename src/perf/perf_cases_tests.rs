use std::collections::HashSet;

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::widgets::Paragraph;

use super::{bench, bench_within, fixture, ms, within};
use crate::engine::store::Event;
use crate::features::chat::ask::Picker;
use crate::features::chat::{self, Colors, Fold, Look, Thoughts, Thread};

fn thread(turns: usize) -> Thread {
    let mut thread = Thread::default();

    for event in &fixture::events(turns) {
        thread.push(event);
    }

    thread
}

#[test]
#[ignore = "perf: just perf"]
fn log_parse_2k_events() {
    let lines: String = fixture::events(250)
        .iter()
        .map(|event| serde_json::to_string(event).unwrap() + "\n")
        .collect();

    bench("log parse 2k events", || {
        lines
            .lines()
            .filter_map(|line| serde_json::from_str::<Event>(line).ok())
            .count()
    });
}

#[test]
#[ignore = "perf: just perf"]
fn thread_fold_2k_events() {
    let events = fixture::events(250);

    bench("thread fold 2k events", || {
        let mut thread = Thread::default();

        for event in &events {
            thread.push(event);
        }

        thread
    });
}

#[test]
#[ignore = "perf: just perf"]
fn thread_draw_250_turns() {
    let thread = thread(250);
    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let colors = Colors::from([("ada".to_string(), ratatui::style::Color::Cyan)]);

    for look in [Look::Bubbles, Look::Lines] {
        bench(&format!("thread draw 250 turns {look:?}"), || {
            chat::draw(&thread, look, 120, &colors, &[], &fold, &Picker::default())
                .rows
                .len()
        });
    }
}

/// A streamed chunk on a long thread (the live text is the only new item). At 60 frames a
/// second this is the stream's CPU cost.
#[test]
#[ignore = "perf: just perf"]
fn thread_draw_2000_turns_streaming() {
    let mut thread = thread(2000);
    let none = HashSet::new();
    let fold = Fold {
        runs: &none,
        all_runs: false,
        thoughts: Thoughts::Hidden,
        open_thoughts: &none,
        all_thoughts: false,
        parts: &HashSet::new(),
        steps: &HashSet::new(),
    };
    let colors = Colors::from([("ada".to_string(), ratatui::style::Color::Cyan)]);
    let mut chunk = 0;
    let mut previous = chat::Drawn::default();

    // the 1st call: the thread opens (every row laid out once, about 21 ms at 2000 turns); each
    // chunk after it keeps the earlier turns' rows (`chat::prefix`)
    bench_within(
        "thread draw 2000 turns, 1 streamed chunk",
        std::time::Duration::from_millis(40),
        || {
            chunk += 1;
            thread.items.push(chat::Item::Text {
                agent: "ada".into(),
                text: format!("live text {chunk}"),
                ts: 0,
                thoughts: Vec::new(),
                key: 0,
            });

            previous = chat::draw_reusing(
                &thread,
                (Look::Bubbles, 120),
                &colors,
                &[],
                &fold,
                &Picker::default(),
                std::mem::take(&mut previous),
            );
            thread.items.pop();
            previous.rows.len()
        },
    );
}

/// ctrl+f in a long chat: 1 key of the query runs the match over every message (cold: the
/// texts of the items built once).
#[test]
#[ignore = "perf: just perf"]
fn chat_search_1k_turns() {
    let thread = thread(1000);
    let mut search = crate::features::chat::chat_search::ChatSearch::default();

    search.open();
    let mut count = 0u32;

    bench(&format!("chat search {} items (1 key)", thread.items.len()), || {
        count += 1;
        search.input.set_text(if count.is_multiple_of(2) {
            "deploy fix"
        } else {
            "deploy fi"
        });
        search.refresh(&thread)
    });
}

#[test]
#[ignore = "perf: just perf"]
fn frame_paint_200x60() {
    let lines: Vec<_> = crate::ui::markdown::markdown(&fixture::markdown(20), 200, &[])
        .into_iter()
        .map(|rendered| rendered.line)
        .collect();
    let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();

    bench("frame paint 200x60", || {
        term.draw(|frame| frame.render_widget(Paragraph::new(lines.clone()), frame.area()))
            .map(|_| ())
    });
}

/// A key in the code tab's editor until its frame: the key's bytes to the PTY, then the whole
/// view drawn, the editor's full 100x60 grid in it, the chat right of it.
#[test]
#[ignore = "perf: just perf"]
fn code_tab_key_to_frame_200x60() {
    let mut step = code_tab("seq 100000 100600 | paste -sd ' '; stty -echo; cat >/dev/null");

    // the editor up and its screen full before the clock runs
    step('a');
    std::thread::sleep(std::time::Duration::from_millis(500));

    bench("code tab: key → frame 200x60", || step('x'));
}

/// A frame while the editor floods its PTY (5 MB, a build log in a terminal): the parser and
/// the draw share the grid's lock.
#[test]
#[ignore = "perf: just perf"]
fn code_tab_frame_in_a_flood_200x60() {
    let mut step = code_tab("stty -echo; yes 0123456789abcdef | head -c 5000000; cat >/dev/null");

    step('a');

    bench("code tab: frame in a 5 MB flood 200x60", || step('x'));
}

/// A view in a 200x60 terminal with SCRIPT as the code tab's editor; each step: 1 key, 1 frame.
fn code_tab(script: &str) -> impl FnMut(char) {
    let editor = crate::features::code::Editor {
        name: "fill".into(),
        argv: ["sh", "-c", script].map(String::from).to_vec(),
        open: crate::features::code::Open::Manual,
        socket: None,
    };

    crate::screens::thread_view::code_key_frame(std::path::Path::new(env!("CARGO_MANIFEST_DIR")), editor, (200, 60))
}

/// 8 agents' avatars in 1 frame (a thread with a full crew): the solid render casts 4 rays per
/// dot, the outline 1; the heaviest shapes of each family.
#[test]
#[ignore = "perf: just perf"]
fn avatars_8_agents_1_frame() {
    use crate::domain::avatar::{Avatar, Cat, Status};

    let crew: Vec<Avatar> = [
        (Cat::Bio, 29),
        (Cat::Space, 4),
        (Cat::Space, 48),
        (Cat::Geo, 85),
        (Cat::GeoB, 120),
        (Cat::BioB, 7),
        (Cat::SpaceB, 59),
        (Cat::Regi, 36),
    ]
    .into_iter()
    .map(|(cat, idx)| Avatar {
        cat,
        idx,
        eyes: None,
        speed: 1.0,
    })
    .collect();
    let mut time = 0.0;

    bench("avatars: 8 agents, 1 frame", || {
        time += 0.033;
        crew.iter()
            .map(|avatar| avatar.cells(Status::Working, time).len())
            .sum::<usize>()
    });
}

/// The avatar picker's grid: 60 avatars of 1 category in 1 frame (the heaviest: bio, solid).
#[test]
#[ignore = "perf: just perf"]
fn avatar_picker_60_avatars_1_frame() {
    use crate::domain::avatar::{Avatar, Cat, Status, rows_of};

    let grid: Vec<Avatar> = (0..60)
        .map(|idx| Avatar {
            cat: Cat::Bio,
            idx,
            eyes: None,
            speed: 1.0,
        })
        .collect();
    let mut time = 0.0;

    bench("avatar picker: 60 avatars, 1 frame", || {
        time += 0.033;
        rows_of(&grid, Status::Working, time).len()
    });
}

#[test]
#[ignore = "perf: just perf"]
fn markdown_100_blocks() {
    let md = fixture::markdown(100);

    bench("markdown 100 blocks", || {
        crate::ui::markdown::markdown(&md, 100, &[]).len()
    });
}

#[test]
#[ignore = "perf: just perf"]
fn highlight_rust_200_lines() {
    // 1st call: the syntax set loads; a new text each run: 0 cache hits
    let block: String = fixture::RUST.lines().take(200).collect::<Vec<_>>().join("\n");

    assert_eq!(block.lines().count(), 200);

    let mut count = 0;

    bench("highlight rust 200 lines", || {
        count += 1;
        crate::ui::code::highlight(&format!("{block}\n// {count}"), "rust")
    });
}

/// The 1st code block of a session: the syntax set loads. Valid only as the 1st case that
/// highlights: libtest runs the cases by name, `a_` sorts it 1st.
#[test]
#[ignore = "perf: just perf"]
fn a_syntax_set_load() {
    bench("syntax set load (1st block)", || {
        crate::ui::code::highlight("fn main() {}", "rust")
    });
}

#[test]
#[ignore = "perf: just perf"]
fn diff_parse_50_files() {
    let diff = fixture::diff(50);

    bench("diff parse 50 files", || crate::features::changes::parse(&diff).len());
}

#[test]
#[ignore = "perf: just perf"]
fn word_marks_long_line() {
    let old: Vec<char> = "let value = compute(alpha, beta, gamma); ".repeat(40).chars().collect();
    let new: Vec<char> = "let value = compute(alpha, delta, gamma); "
        .repeat(40)
        .chars()
        .collect();

    bench("word marks 1.6k chars", || {
        crate::features::changes::word_marks(&old, &new)
    });
}

/// The new-thread form's submit → the thread view's 1st frame: the plan, thread.json, the host
/// start, the view (as `main.rs` runs it). 1 case per target kind. The host: the release
/// binary (`just perf` builds it), 0 roster agent (its delivery fails, 0 harness runs).
/// Between runs (untimed): the last host logged its task, made its worktree, pulled main.
#[test]
#[ignore = "perf: just perf"]
fn thread_start_submit_to_1st_frame() {
    super::start::run();
}

/// A copy key (selection, path, code block): the UI thread's part of `clip::copy` with 64 KB.
/// The tool: `cat` (the same spawn, pipe and wait as pbcopy / wl-copy, 0 write to the
/// owner's clipboard). The tool's own run (off the UI thread) prints for reference.
#[test]
#[ignore = "perf: just perf"]
fn clipboard_copy_64k() {
    let text = fixture::RUST.chars().cycle().take(64 << 10).collect::<String>();
    let cat: [(&str, &[&str]); 1] = [("cat", &[])];

    bench("clipboard copy 64 KB", || {
        assert!(crate::infra::clip::copy_with(&cat, &text, false));
    });

    super::measure("clipboard tool run (off UI)", || {
        crate::infra::clip::copy_with(&cat, &text, true)
    });
}

/// The MCP tab's edit form (budget 50 ms per step): its open (`a` + a frame) and its save
/// (ctrl+s + a frame: the file, the agents picker). The secret: a `${VAR}` reference (a
/// keychain value: its write runs off the UI thread, 0 write to the owner's keychain here).
#[test]
#[ignore = "perf: just perf"]
fn mcp_edit_form_open_and_save() {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    use std::time::Duration;

    const FORM: Duration = Duration::from_millis(50);

    let mut term = Terminal::new(TestBackend::new(160, 50)).unwrap();

    let mut draw_tab = |tab: &mut crate::features::settings::mcp_tab::McpTab| {
        term.draw(|frame| tab.draw(frame, frame.area(), true))
            .map(|_| ())
            .unwrap();
    };

    bench_within("mcp form open", FORM, || {
        let mut tab = crate::features::settings::mcp_tab::McpTab::new();

        mcp_key(&mut tab, KeyCode::Char('a'), KeyModifiers::NONE);
        draw_tab(&mut tab);
    });

    let mut count = 0;

    let worst = super::measure_budget(
        "mcp form save",
        FORM,
        || {
            count += 1;
            mcp_form(count)
        },
        |mut tab| {
            mcp_key(&mut tab, KeyCode::Char('s'), KeyModifiers::CONTROL);
            draw_tab(&mut tab);
            tab
        },
    );

    within(worst < FORM, || {
        format!("mcp form save: {:.2} ms ≥ budget 50 ms", ms(worst))
    });

    let saved = crate::engine::servers::load().unwrap();

    assert!(
        saved
            .iter()
            .any(|server| server.name == "perf-1"
                && server.env.get("TOKEN").map(String::as_str) == Some("${PERF_TOKEN}")),
        "{saved:?}"
    );
}

/// Archive from the thread list: the yes (enter) + 1 frame, the card gone from the list in
/// that step. The thread: a worktree with 5k ignored files (a `node_modules`); the job (host
/// stop, stash, worktree out) runs on its own thread, its time prints for reference.
#[test]
#[ignore = "perf: just perf"]
fn archive_yes_to_card_gone() {
    super::archive::run();
}

/// The owner's case: an agent commits in its worktree → the card's label. 80 threads, 30
/// worktrees of 1 repo, the real watcher + landed worker. Budget: change → read start and
/// read end → card on screen, each < 20 ms; the git read itself prints for reference.
#[test]
#[ignore = "perf: just perf"]
fn landed_refresh_after_commit() {
    super::landed::run();
}

/// The owner's case: the changes view on an agent's worktree, the real watcher. 1 edit, atomic
/// writes (temp file + rename), a burst of edits: the git reads and dissolves they cost.
#[test]
#[ignore = "perf: just perf"]
fn changes_reads_per_edit() {
    let cases = super::changes_reads::run();

    assert_eq!(cases.edit.reads, 1, "1 edit: {:?}", cases.edit);
    assert_eq!(
        cases.same_text.reads, 1,
        "the read wrote the index: {:?}",
        cases.same_text
    );
    assert!(cases.burst.reads <= 2, "burst: {:?}", cases.burst);
    assert_eq!(cases.atomic.stray_rows, 0, "temp files showed: {:?}", cases.atomic);
    assert_eq!(
        (cases.nested.stray_rows, cases.nested.dissolves),
        (0, 0),
        "nested worktree: {:?}",
        cases.nested
    );
}

/// The settings: 1 frame of the rail, the rows and the detail, then a search over every setting.
#[test]
#[ignore = "perf: just perf"]
fn settings_frame_and_search() {
    let directory = std::env::temp_dir().join(format!("codehead-perf-settings-{}", std::process::id()));

    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("codehead.toml"), "notes = '~/notes'\n").unwrap();

    let mut settings = crate::features::settings::Settings::new(directory.join("codehead.toml"));
    let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();
    let key = ratatui::crossterm::event::KeyEvent::new;
    let none = ratatui::crossterm::event::KeyModifiers::NONE;
    let control = ratatui::crossterm::event::KeyModifiers::CONTROL;

    bench("settings frame 200x60", || {
        term.draw(|frame| settings.draw(frame, frame.area(), true)).map(|_| ())
    });

    bench("settings search + frame", || {
        settings.key(key(ratatui::crossterm::event::KeyCode::Char('f'), control));
        settings.key(key(ratatui::crossterm::event::KeyCode::Char('s'), none));
        settings.key(key(ratatui::crossterm::event::KeyCode::Char('a'), none));

        let drawn = term.draw(|frame| settings.draw(frame, frame.area(), true)).map(|_| ());

        settings.key(key(ratatui::crossterm::event::KeyCode::Esc, none));
        drawn
    });

    let _ = std::fs::remove_dir_all(directory);
}

#[test]
#[ignore = "perf: just perf"]
fn fuzzy_rank_10k_paths() {
    let paths = fixture::paths(10_000);

    bench("fuzzy rank 10k paths", || {
        crate::ui::fuzzy::rank(&paths, "eng mod fil", std::clone::Clone::clone, |_| String::new()).len()
    });
}

fn mcp_key(
    tab: &mut crate::features::settings::mcp_tab::McpTab,
    code: ratatui::crossterm::event::KeyCode,
    modifiers: ratatui::crossterm::event::KeyModifiers,
) {
    tab.key(ratatui::crossterm::event::KeyEvent::new(code, modifiers));
}

fn mcp_text(tab: &mut crate::features::settings::mcp_tab::McpTab, text: &str) {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};

    for character in text.chars() {
        mcp_key(tab, KeyCode::Char(character), KeyModifiers::NONE);
    }
}

fn mcp_form(count: usize) -> crate::features::settings::mcp_tab::McpTab {
    use ratatui::crossterm::event::{KeyCode, KeyModifiers};
    let mut tab = crate::features::settings::mcp_tab::McpTab::new();

    mcp_key(&mut tab, KeyCode::Char('a'), KeyModifiers::NONE);
    mcp_text(&mut tab, &format!("perf-{count}"));
    mcp_key(&mut tab, KeyCode::Down, KeyModifiers::NONE);
    mcp_key(&mut tab, KeyCode::Down, KeyModifiers::NONE);
    mcp_text(&mut tab, "npx -y perf-server --port 4000");
    mcp_key(&mut tab, KeyCode::Down, KeyModifiers::NONE);
    mcp_text(&mut tab, "TOKEN=${PERF_TOKEN}");

    tab
}

#[test]
#[ignore = "perf: just perf"]
fn mention_repo_menu_500_threads() {
    use crate::features::prompt_input::command::{Command, Item, open_test_repos};

    let threads: Vec<Item> = (0..500_u64)
        .map(|i| Item {
            label: format!("thread {i}"),
            detail: "main · 2h".into(),
            insert: format!("thread {i}"),
            time: i,
            group: format!("/r/repo-{}", i % 20),
            id: format!("{i:016x}"),
            ..Default::default()
        })
        .collect();

    let mut input = crate::ui::textarea::TextArea::new(false, "");

    input.set_text(">");
    input.move_end();

    let mut command = Command::default();
    let mut term = Terminal::new(TestBackend::new(200, 60)).unwrap();

    open_test_repos(&input, &mut command, threads, "/r/repo-0");

    bench("mention repo menu 500 threads", || {
        term.draw(|frame| command.render(frame, &input, frame.area(), ratatui::layout::Rect::new(0, 56, 200, 4)))
            .unwrap();
    });
}

/// The background card read of the sidebar's thread list (140 threads, 101 archived, 600 KB
/// logs; its end shows the cards): < 20 ms.
#[test]
#[ignore = "perf: just perf"]
fn sidebar_thread_cards() {
    super::thread_cards::read();
}

/// The sequences tab: a key on the canvas, then its frame (resolve, lint, cards, arcs, inspector).
#[test]
#[ignore = "perf: just perf"]
fn sequences_canvas_key_to_frame_200x60() {
    crate::engine::sequences::fixtures::install();

    let mut tab = crate::features::sequences::SequencesTab::new(None);
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(200, 60)).unwrap();

    let press = |tab: &mut crate::features::sequences::SequencesTab, code| {
        tab.key(ratatui::crossterm::event::KeyEvent::new(
            code,
            ratatui::crossterm::event::KeyModifiers::NONE,
        ))
    };

    // the longest built-in: new feature, 9 steps, gates and a loop
    for _ in 0..5 {
        press(&mut tab, ratatui::crossterm::event::KeyCode::Down);
    }

    press(&mut tab, ratatui::crossterm::event::KeyCode::Enter);
    let mut down = true;

    bench("sequences canvas key + frame", || {
        down = !down;
        press(
            &mut tab,
            if down {
                ratatui::crossterm::event::KeyCode::Down
            } else {
                ratatui::crossterm::event::KeyCode::Up
            },
        );
        terminal.draw(|frame| tab.draw(frame, frame.area(), true)).unwrap();
    });
}
