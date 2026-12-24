use super::super::start_screen_tests::{buffer, dump, key, test_app};
use super::super::{App, Field, Outcome, Screen};
use crate::domain::spaces::{self, Space};
use crate::infra::fixture::{sh, temp_dir};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};

/// An app on a new git repo (origin owner HANS) with the spaces personal (user hans) and work (owner acme).
fn app_with_spaces(tag: &str, work_root: Option<&str>) -> (App, std::path::PathBuf) {
    let repo = temp_dir(&format!("task-space-{tag}"));
    let dir = temp_dir(&format!("task-space-{tag}-spaces"));
    let roots = work_root.map_or_default(|root| format!("roots = [\"{root}\"]\n"));

    sh(
        &repo,
        "git init -q && git remote add origin git@github.com:hans/dotfiles.git",
    );
    std::fs::write(
        dir.join("personal.toml"),
        "name = \"personal\"\n[github]\nuser = \"hans\"\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("work.toml"),
        format!("name = \"work\"\n{roots}[github]\nowners = [\"acme\"]\n"),
    )
    .unwrap();

    let mut app = test_app();

    app.set_repo(super::super::repo_pick::Entry {
        name: "dotfiles".into(),
        path: repo.clone(),
        git: true,
        clone: None,
    });
    app.task_space.dir.clone_from(&dir);
    app.task_space.set_spaces(spaces::load(&dir).unwrap());
    app.compose.screen = Screen::Compose;
    app.compose.prompt.set_text("Fix the deploy script");

    (app, repo)
}

fn space_of(app: &App, id: &str) -> Space {
    spaces::load(&app.task_space.dir)
        .unwrap()
        .into_iter()
        .find(|space| space.id == id)
        .unwrap()
}

#[test]
fn a_repo_in_a_space_shows_its_chip_and_0_space_row() {
    let repo = temp_dir("task-space-in");
    let (mut app, _) = app_with_spaces("in", Some(&repo.display().to_string()));

    app.set_repo(super::super::repo_pick::Entry {
        name: "platform".into(),
        path: repo.clone(),
        git: true,
        clone: None,
    });
    let text = dump(&mut app, 140, 50);

    assert!(text.contains("work"), "{text}");
    assert!(!app.fields().contains(&Field::Space));
    assert_eq!(app.thread_space().as_deref(), Some("work"));
}

#[test]
fn a_repo_in_no_space_shows_the_row_preselected_by_its_owner() {
    let (mut app, repo) = app_with_spaces("none", None);
    let folder = repo.file_name().unwrap().to_string_lossy().into_owned();

    let text = dump(&mut app, 140, 50);

    assert!(text.contains("  0 space"), "{text}");
    assert!(text.contains("personal"), "{text}");
    assert!(text.contains("+ new space"), "{text}");
    assert!(
        text.contains(&format!(
            "          adds {folder} to personal · suggested by github owner hans"
        )),
        "the action first, the repo as the repo row names it, in the value column: {text}"
    );
    assert!(app.fields().contains(&Field::Space));
    assert_eq!(app.task_space.picked.as_deref(), Some("personal"));

    let narrow = dump(&mut app, 60, 50);

    assert!(
        narrow
            .lines()
            .any(|row| row.contains(&format!("adds {folder} to")) && row.trim_end().ends_with('…')),
        "cut with …: {narrow}"
    );
}

#[test]
fn the_start_waits_for_a_pick_and_the_pick_writes_roots_and_owner() {
    let (mut app, repo) = app_with_spaces("pick", None);

    dump(&mut app, 140, 50);
    app.task_space.picked = None;
    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    let waited = app.outcome.is_none();
    let field = app.compose.field;

    // the work space: 2nd on the row
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);
    let work = space_of(&app, "work");

    assert!(waited);
    assert!(field == Field::Space);
    assert!(matches!(app.outcome, Some(Outcome::New { ref space, .. }) if space.as_deref() == Some("work")));
    assert_eq!(
        work.roots,
        vec![crate::infra::paths::tilde(repo.canonicalize().unwrap())]
    );
    assert_eq!(work.github.owners, vec!["acme".to_string(), "hans".to_string()]);
}

#[test]
fn new_space_round_trip_returns_with_the_space_picked() {
    let (mut app, repo) = app_with_spaces("new", None);

    dump(&mut app, 140, 50);
    app.compose.field = Field::Space;
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let form = dump(&mut app, 140, 50);

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    for letter in "dots".chars() {
        key(&mut app, KeyCode::Char(letter), KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    // past the last row (cancel), then 1 up: save
    for _ in 0..30 {
        key(&mut app, KeyCode::Down, KeyModifiers::NONE);
    }

    key(&mut app, KeyCode::Up, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    let back = dump(&mut app, 140, 50);
    let dots = space_of(&app, "dots");

    assert!(form.contains("new space"), "{form}");
    assert!(app.task_space.form.is_none());
    assert_eq!(app.task_space.picked.as_deref(), Some("dots"));
    assert!(back.contains("dots"), "{back}");
    assert_eq!(
        dots.roots,
        vec![crate::infra::paths::tilde(repo.canonicalize().unwrap())]
    );
}

#[test]
fn new_space_cancel_returns_with_0_change() {
    let (mut app, _) = app_with_spaces("cancel", None);

    dump(&mut app, 140, 50);
    app.compose.field = Field::Space;
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);
    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.task_space.form.is_none());
    assert_eq!(spaces::load(&app.task_space.dir).unwrap().len(), 2);
    assert_eq!(space_of(&app, "work").roots, Vec::<String>::new());
    assert!(app.compose.field == Field::Space);
}

/// The wide form: ← on work picks personal, the sidebar takes the keys only from the 1st space.
#[test]
fn left_on_the_space_row_picks_the_space_before_then_enters_the_sidebar() {
    let (mut app, _) = app_with_spaces("left", None);

    dump(&mut app, 160, 50);
    app.compose.field = Field::Space;
    key(&mut app, KeyCode::Right, KeyModifiers::NONE);
    let work = app.task_space.picked.clone();

    key(&mut app, KeyCode::Left, KeyModifiers::NONE);
    let personal = app.task_space.picked.clone();
    let stayed = app.compose.field == Field::Space;

    app.task_space.picked = None;
    key(&mut app, KeyCode::Char(' '), KeyModifiers::NONE);
    let spaced = app.task_space.picked.clone();
    let row = dump(&mut app, 160, 50);

    key(&mut app, KeyCode::Left, KeyModifiers::NONE);

    assert!(app.compose.sidebar.shown());
    assert_eq!(work.as_deref(), Some("work"));
    assert_eq!(personal.as_deref(), Some("personal"));
    assert!(stayed);
    assert_eq!(spaced.as_deref(), Some("personal"));
    assert!(row.contains("personal"), "{row}");
    assert!(app.compose.field == Field::Agents);
}

#[test]
fn agent_picks_hide_the_agents_the_space_cannot_reach() {
    let (mut app, _) = app_with_spaces("reach", None);

    app.agent_list.agents = vec![
        crate::domain::agents::Agent {
            name: "amon".into(),
            harness: "claude".into(),
            ..Default::default()
        },
        crate::domain::agents::Agent {
            name: "wally".into(),
            harness: "codex".into(),
            space: Some("work".into()),
            ..Default::default()
        },
    ];
    let personal = dump(&mut app, 140, 50);

    app.task_space.picked = Some("work".into());
    let work = dump(&mut app, 140, 50);

    assert!(!personal.contains("wally"), "{personal}");
    assert!(work.contains("wally"), "{work}");
}

/// The dump's new thread: a repo of 0 space, its owner suggests personal.
pub(crate) fn new_thread_of_0_space(width: u16, height: u16) -> ratatui::buffer::Buffer {
    let (mut app, _) = app_with_spaces("dump", None);

    buffer(&mut app, width, height)
}

/// A space file with a typo: the repo's space is unknown, so 0 thread starts outside its walls.
#[test]
fn a_broken_space_file_stops_the_start() {
    let (mut app, _repo) = app_with_spaces("broken", None);

    dump(&mut app, 140, 50);
    std::fs::write(app.task_space.dir.join("work.toml"), "name = \"work").unwrap();
    let read = spaces::all_in(&app.task_space.dir);

    app.task_space.take(read);
    key(&mut app, KeyCode::Enter, KeyModifiers::CONTROL);

    assert!(app.outcome.is_none());
    assert!(app.space_ready().unwrap_err().contains("spaces/work.toml"));
}

#[test]
fn a_reload_of_the_spaces_keeps_the_pick() {
    let (mut app, _) = app_with_spaces("reload", None);

    app.sync_task_space();
    app.task_space.picked = Some("work".into());

    let spaces = app.task_space.spaces.clone();

    app.task_space.set_spaces(spaces);
    app.sync_task_space();

    assert_eq!(app.thread_space().as_deref(), Some("work"));
}

#[test]
fn a_dry_start_writes_nothing_to_the_picked_space() {
    let (mut app, repo) = app_with_spaces("dry", None);

    app.cfg.dry = true;
    app.sync_task_space();
    app.start();

    assert!(app.outcome.is_some());
    assert!(!space_of(&app, "personal").roots.contains(&repo.display().to_string()));
}
