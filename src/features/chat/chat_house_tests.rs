use crate::engine::checks::{Kind as Check, Run, State};
use crate::engine::store::Kind;
use crate::features::chat::tests::sections::Scene;

fn start(scene: &mut Scene, kinds: &[Check]) {
    // a round older than its host's process is lost
    scene.now = scene.now.max(crate::engine::now_ms());
    scene.codehead(
        1,
        Kind::Checks {
            running: kinds.to_vec(),
            runs: Vec::new(),
            moved: false,
            pid: std::process::id(),
        },
    );
}

fn end(scene: &mut Scene, runs: Vec<Run>, moved: bool) {
    scene.codehead(
        30,
        Kind::Checks {
            running: Vec::new(),
            runs,
            moved,
            pid: std::process::id(),
        },
    );
}

fn green(kind: Check, passed: Option<u64>) -> Run {
    Run {
        kind,
        state: State::Pass,
        passed,
        seconds: 10.0,
        ..Run::default()
    }
}

fn red_lint() -> Run {
    let output = "error: this block is too nested\n  --> src/rows.rs:12:5\n   |\n12 |     if x {\n";

    Run {
        kind: Check::Lint,
        state: State::Fail,
        seconds: 16.0,
        causes: crate::domain::outcome::causes::causes(output),
        ..Run::default()
    }
}

/// The rows of a running or lost round: 0 mark, nothing opens under them.
fn still(scene: &Scene) -> Vec<String> {
    scene
        .text()
        .lines()
        .filter(|row| row.contains("checking") || row.contains("codehead quit"))
        .filter(|row| !row.contains("still checking"))
        .map(|row| {
            row.split("  ")
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join("  ")
        })
        .collect()
}

fn band(scene: &mut Scene) {
    scene.push(Kind::Status {
        state: "review".into(),
        note: "the menu is live".into(),
    });
}

#[test]
fn a_round_runs_under_the_band_and_ends_in_1_green_row() {
    let mut scene = Scene::new();

    band(&mut scene);
    start(&mut scene, &[Check::Test, Check::Lint]);

    // the time of a running row is the wall clock's
    assert!(
        still(&scene)[0].starts_with("checking  tests, lint  by codehead  ◦"),
        "{:?}",
        still(&scene)
    );
    assert!(scene.text().contains("codehead is still checking"), "{}", scene.text());

    end(
        &mut scene,
        vec![green(Check::Test, Some(2058)), green(Check::Lint, None)],
        false,
    );
    let text = scene.text();

    assert_eq!(
        scene.rows(),
        ["▸ checked  tests, lint  2,058 passed, by codehead  ✓  20s"]
    );
    assert!(!text.contains("still checking"), "{text}");
}

#[test]
fn each_red_check_has_its_own_row_and_names_it_on_the_band() {
    let mut scene = Scene::new();

    band(&mut scene);
    start(&mut scene, &[Check::Test, Check::Lint]);
    end(&mut scene, vec![green(Check::Test, Some(3)), red_lint()], false);

    assert_eq!(
        scene.rows(),
        [
            "▸ checked  tests  3 passed, by codehead  ✓  10s",
            "▸ checked  lint  this block is too nested  1 error, by codehead  ✗  16s",
        ]
    );
    assert!(scene.text().contains("lint is red"), "{}", scene.text());

    scene.toggle(1);
    let text = scene.text();

    assert!(text.contains("rows.rs:12"), "{text}");
}

#[test]
fn a_round_on_moving_files_and_one_before_an_edit_are_grey() {
    let mut scene = Scene::new();

    start(&mut scene, &[Check::Lint]);
    end(&mut scene, vec![red_lint()], true);

    let rows = scene.rows();

    assert!(rows[0].contains("files changed while it ran"), "{rows:?}");

    let mut later = Scene::new();

    start(&mut later, &[Check::Test]);
    end(&mut later, vec![green(Check::Test, Some(3))], false);
    later.edit("src/rows.rs", "a", "b");

    let drawn = later.drawn();
    let row = (0..drawn.rows.len())
        .find(|i| drawn.hits.contains_key(i))
        .map(|i| &drawn.rows[i])
        .unwrap();
    let tick = row.line.spans.iter().find(|span| span.content == "✓").unwrap();

    assert_eq!(tick.style, crate::ui::theme::muted());
}

#[test]
fn a_round_whose_codehead_quit_says_so_and_opens_nothing() {
    let mut scene = Scene::new();

    start(&mut scene, &[Check::Test]);
    start(&mut scene, &[Check::Lint]);

    let rows = still(&scene);

    assert_eq!(rows[0], "checked  tests  codehead quit before it ended");
    assert!(rows[1].starts_with("checking  lint  by codehead  ◦"), "{rows:?}");
    assert!(scene.rows().is_empty(), "0 mark: nothing opens");
}

#[test]
fn a_narrow_row_drops_by_codehead_first() {
    let mut scene = Scene::new();

    scene.width = 48;
    start(&mut scene, &[Check::Test]);
    end(&mut scene, vec![green(Check::Test, Some(3))], false);

    let rows = scene.rows();

    assert!(!rows[0].contains("by codehead"), "{rows:?}");
    assert!(rows[0].ends_with("✓  10s"), "{rows:?}");
}

#[test]
fn the_green_row_opens_to_each_command_with_its_count_and_time() {
    let mut scene = Scene::new();

    start(&mut scene, &[Check::Test, Check::Lint]);

    let lint = Run {
        command: "cargo clippy".into(),
        ..green(Check::Lint, None)
    };
    let tests = Run {
        command: "cargo test".into(),
        ..green(Check::Test, Some(2058))
    };

    end(&mut scene, vec![tests, lint], false);
    scene.toggle(0);
    let text = scene.text();

    assert!(scene.rows()[0].starts_with("▾ checked"), "{text}");
    assert!(
        text.contains("cargo test") && text.contains("2,058 passed, 10s"),
        "{text}"
    );
    assert!(text.contains("cargo clippy"), "{text}");
}

#[test]
fn a_new_round_takes_the_whole_old_sentence_away() {
    assert_eq!(
        super::with_checks("ask me, lint, types and tests are red", super::STILL),
        format!("ask me, {}", super::STILL)
    );
}

/// The host is gone and its pid is another process now: the round is lost, it never runs on.
#[test]
fn a_reused_pid_never_keeps_a_round_running() {
    let round = |started| super::House {
        started,
        pid: std::process::id(),
        ..super::House::default()
    };

    assert!(!round(crate::engine::now_ms()).is_lost());
    assert!(round(1_000).is_lost(), "a round of 1970");
}
