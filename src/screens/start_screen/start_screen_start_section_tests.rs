//! The section `start` of the form: its lines, its keys and the number of keys to a start.

use super::start_lines::{Mark, Step};
use super::start_screen_tests::{drawn, key, test_app, type_text};
use super::{App, Field, Outcome, Screen, Target};
use crate::domain::agents::Agent;
use crate::domain::spaces;
use crate::infra::fixture::{sh, temp_dir};
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};

/// The short form on a new git repo `acme`, agents DMON, ENOCH, EVA and HAL, 0 picked; SPACES:
/// 2 spaces (personal, work), each with a claude subscription, the repo in 0 of them.
pub(super) fn form(tag: &str, with_spaces: bool) -> App {
    let repo = temp_dir(&format!("start-section-{tag}")).join("acme");
    let dir = temp_dir(&format!("start-section-{tag}-spaces"));

    std::fs::create_dir_all(&repo).unwrap();
    sh(
        &repo,
        "git init -q -b main && echo 1 > a && git add a && git commit -qm 1",
    );

    for name in ["personal", "work"].iter().filter(|_| with_spaces) {
        std::fs::write(
            dir.join(format!("{name}.toml")),
            format!("name = \"{name}\"\nsubscriptions = [\"claude@{name}\"]\n"),
        )
        .unwrap();
    }

    let mut app = test_app();

    app.agent_list.agents = ["DMON", "ENOCH", "EVA", "HAL"]
        .map(|name| Agent {
            name: name.into(),
            harness: "claude".into(),
            ..Default::default()
        })
        .into();
    app.task_space.dir.clone_from(&dir);
    app.task_space.set_spaces(spaces::all_in(&dir));
    app.compose.short = true;
    app.compose.screen = Screen::Compose;
    open_repo(&mut app, &repo);
    app.clear_task();
    app.compose.field = Field::Prompt;

    app
}

pub(super) fn open_repo(app: &mut App, repo: &std::path::Path) {
    app.set_repo(super::repo_pick::Entry {
        name: "acme".into(),
        path: repo.to_path_buf(),
        git: true,
        clone: None,
    });
}

fn press(app: &mut App, code: KeyCode) {
    key(app, code, KeyModifiers::NONE);
}

pub(super) fn send(app: &mut App) {
    key(app, KeyCode::Enter, KeyModifiers::CONTROL);
}

fn click(app: &mut App, step: Step, way: Option<usize>) {
    let (area, ..) = *app
        .compose
        .start
        .areas
        .iter()
        .find(|(_, at, pill)| (*at, *pill) == (step, way))
        .unwrap();

    app.mouse(MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: area.x + 1,
        row: area.y,
        modifiers: KeyModifiers::NONE,
    });
}

pub(super) fn marks(app: &App) -> Vec<(Step, Mark)> {
    app.start_lines().iter().map(|line| (line.step, line.mark)).collect()
}

/// The repo of APP was started with AGENTS before, its form is new.
pub(super) fn started_before(app: &mut App, agents: &[&str]) {
    let agents: Vec<String> = agents.iter().map(ToString::to_string).collect();

    super::repo_defaults::set_last_agents(&app.flow_key(), &agents);
    app.clear_task();
}

#[test]
fn the_next_thread_with_the_same_agents_starts_at_once() {
    let mut app = form("next", false);

    started_before(&mut app, &["EVA", "DMON"]);
    type_text(&mut app, "Fix the webhook retries");
    let screen = drawn(&mut app, 80, 24);

    assert!(
        screen.contains("agents · EVA leads, DMON joins · as last time in acme"),
        "{screen}"
    );
    assert!(app.outcome.is_none(), "0 start before ctrl+enter");

    send(&mut app);

    assert!(app.outcome.is_some());
    assert_eq!(app.compose.picks, ["EVA", "DMON"]);
}

#[test]
fn the_first_thread_of_a_repo_goes_over_the_agents() {
    let mut app = form("first", false);

    type_text(&mut app, "Fix the webhook retries");
    send(&mut app);

    assert!(app.outcome.is_none() && app.compose.field == Field::Agents);

    // type to the agent, pick it, start
    type_text(&mut app, "ev");
    press(&mut app, KeyCode::Char(' '));
    send(&mut app);

    assert_eq!(app.compose.picks, ["EVA"]);
    assert!(app.outcome.is_some());
}

#[test]
fn the_sandbox_off_with_2_spaces_waits_for_1_word_of_the_owner() {
    let mut app = form("sandbox", true);

    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["EVA".into()];
    app.compose.sidebar.device = Some("off".into());
    type_text(&mut app, "Fix the webhook retries");
    send(&mut app);

    assert!(app.compose.field == Field::Start && app.compose.start.step == Step::Sandbox);

    // neither the pick key nor the start key says yes
    press(&mut app, KeyCode::Char(' '));
    send(&mut app);

    assert!(app.outcome.is_none());
    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Open)));

    press(&mut app, KeyCode::Enter);

    let screen = drawn(&mut app, 80, 24);

    assert!(
        screen.contains("off for EVA on this thread · you allowed it"),
        "{screen}"
    );

    send(&mut app);

    assert!(app.outcome.is_some());
}

#[test]
fn another_agent_needs_its_own_word() {
    let mut app = form("own-word", true);

    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["EVA".into()];
    app.compose.sidebar.device = Some("off".into());
    app.focus_start_line(Step::Sandbox);
    press(&mut app, KeyCode::Enter);

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Done)));

    app.compose.picks.push("DMON".into());

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Open)));

    app.clear_task();

    assert_eq!(app.compose.start.allowed, None);
}

/// The word counts where the owner gave it: 0 other space, 0 other repo.
#[test]
fn the_word_on_the_sandbox_stays_in_its_repo_and_space() {
    let mut app = form("word-place", true);
    let first = app.cfg.repo.clone().unwrap();
    let other = temp_dir("start-section-word-other");

    sh(&other, "git init -q -b main && git commit -q --allow-empty -m 1");
    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["EVA".into()];
    app.compose.sidebar.device = Some("off".into());
    app.focus_start_line(Step::Sandbox);
    press(&mut app, KeyCode::Enter);

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Done)));

    app.task_space.picked = Some("work".into());

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Open)));

    app.task_space.picked = Some("personal".into());
    app.cfg.repo = Some(other);

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Open)));

    app.cfg.repo = Some(first);

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Done)));
}

/// The owner's 1st pick works in another space: the start stops, the next one leads on a word.
#[test]
fn nobody_leads_in_place_of_a_pick_out_of_reach() {
    let mut app = form("reach", true);

    app.agent_list.agents[0].space = Some("work".into());
    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["DMON".into(), "EVA".into()];
    type_text(&mut app, "Fix the webhook retries");
    send(&mut app);

    assert!(app.outcome.is_none());
    assert!(app.compose.field == Field::Start && app.compose.start.step == Step::Agents);

    let screen = drawn(&mut app, 80, 24);

    assert!(
        screen.contains("DMON works in work only · the 1st pick leads") && screen.contains("EVA leads"),
        "{screen}"
    );

    click(&mut app, Step::Agents, Some(0));

    assert_eq!(app.compose.picks, ["EVA"]);

    send(&mut app);

    assert!(app.outcome.is_some());
}

/// 0 of the picks are in reach: the agent the owner picks now leads.
#[test]
fn a_pick_leads_when_the_ones_before_are_out_of_reach() {
    let mut app = form("reach-none", true);

    app.agent_list.agents[0].space = Some("work".into());
    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["DMON".into()];
    type_text(&mut app, "Fix the webhook retries");
    send(&mut app);

    assert!(app.outcome.is_none() && app.compose.field == Field::Agents);

    type_text(&mut app, "ev");
    press(&mut app, KeyCode::Char(' '));

    assert_eq!(app.compose.picks, ["EVA"]);
    assert!(marks(&app).contains(&(Step::Agents, Mark::Done)));
}

#[test]
fn a_new_repo_with_2_spaces_and_the_sandbox_off_takes_7_keys() {
    let mut app = form("seven", true);

    app.compose.sidebar.device = Some("off".into());
    type_text(&mut app, "Fix the webhook retries");
    drawn(&mut app, 80, 24);

    for code in [None, Some(' '), None, Some(' '), None, Some('\n'), None] {
        assert!(app.outcome.is_none());

        match code {
            None => send(&mut app),
            Some(' ') => press(&mut app, KeyCode::Char(' ')),
            Some(_) => press(&mut app, KeyCode::Enter),
        }

        drawn(&mut app, 80, 24);
    }

    assert!(app.outcome.is_some());
}

#[test]
fn every_open_line_and_agent_shows_on_the_first_screen() {
    for (width, height) in [(80, 24), (120, 36), (160, 45)] {
        let mut app = form(&format!("sizes-{width}"), true);

        app.compose.picks = vec!["EVA".into(), "DMON".into()];
        app.compose.sidebar.device = Some("off".into());
        type_text(&mut app, "Fix the webhook retries");

        let screen = drawn(&mut app, width, height);

        for text in [
            "Fix the webhook retries",
            "DMON",
            "ENOCH",
            "EVA leads, DMON joins",
            "HAL",
            "○ space",
            "personal",
            "work",
            "+ new space",
            "○ sandbox",
            "off: EVA, DMON could read 2 spaces",
            "2 open",
            "ctrl+enter next open line",
            "more options",
        ] {
            assert!(screen.contains(text), "{width}x{height}: {text}\n{screen}");
        }
    }
}

/// The cursor on a line: its ways come at its end, 0 row moves.
#[test]
fn the_cursor_on_a_line_moves_no_row() {
    for (width, height) in [(80, 24), (160, 45)] {
        let mut app = form(&format!("no-jump-{width}"), true);

        app.compose.picks = vec!["EVA".into()];
        app.compose.sidebar.device = Some("off".into());
        type_text(&mut app, "Fix the webhook retries");
        drawn(&mut app, width, height);

        let rows = |app: &App| -> Vec<(u16, Step)> {
            let areas = app.compose.start.areas.iter();

            areas
                .filter(|(.., way)| way.is_none())
                .map(|(area, step, _)| (area.y, *step))
                .collect()
        };

        let before = rows(&app);

        for (y, step) in before.clone() {
            app.focus_start_line(step);

            let screen = drawn(&mut app, width, height);
            let ways = app.compose.start.areas.iter().filter(|(.., way)| way.is_some());

            assert_eq!(rows(&app), before, "{step:?}\n{screen}");

            let has_ways = app
                .start_lines()
                .iter()
                .any(|line| line.step == step && !line.ways.is_empty());

            assert_eq!(
                ways.clone().any(|(area, at, _)| *at == step && area.y == y),
                has_ways,
                "{step:?}\n{screen}"
            );
        }
    }
}

#[test]
fn a_click_on_a_line_focuses_it_and_on_a_way_takes_it() {
    let mut app = form("mouse", true);

    app.compose.picks = vec!["EVA".into()];
    app.compose.sidebar.device = Some("off".into());
    type_text(&mut app, "Fix the webhook retries");
    drawn(&mut app, 80, 24);

    click(&mut app, Step::Space, Some(1));
    drawn(&mut app, 80, 24);

    assert_eq!(app.task_space.picked.as_deref(), Some("work"));

    click(&mut app, Step::Sandbox, None);

    assert!(app.compose.field == Field::Start && app.compose.start.step == Step::Sandbox);
    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Open)), "1 click: 0 word");

    drawn(&mut app, 80, 24);
    click(&mut app, Step::Sandbox, Some(0));

    assert!(marks(&app).contains(&(Step::Sandbox, Mark::Done)));
    assert_eq!(app.compose.prompt.text(), "Fix the webhook retries");
}

#[test]
fn typing_filters_the_names_of_the_form() {
    let mut app = form("filter", false);

    type_text(&mut app, "Fix the webhook retries");
    app.compose.field = Field::Agents;
    drawn(&mut app, 80, 24);
    type_text(&mut app, "ha");

    let screen = drawn(&mut app, 80, 24);

    assert!(screen.contains("agents › ha  1 of 4"), "{screen}");
    assert!(screen.contains("HAL") && !screen.contains("ENOCH"), "{screen}");

    press(&mut app, KeyCode::Char(' '));
    press(&mut app, KeyCode::Esc);

    assert!(app.compose.sidebar.agent_filter.is_empty() && app.compose.screen == Screen::Compose);
    assert_eq!(app.compose.picks, ["HAL"]);

    drawn(&mut app, 80, 24);
    press(&mut app, KeyCode::Left);

    assert_eq!(app.agent_list.agents[app.compose.pick_cursor].name, "EVA");
}

/// The narrow form's filter ends where the keys leave the agents, and with the task.
#[test]
fn the_filter_of_the_form_goes_with_the_keys() {
    let mut app = form("filter-leaves", false);

    app.compose.field = Field::Agents;

    for leave in [KeyCode::Tab, KeyCode::Enter] {
        app.tabs_focus = false;
        app.compose.field = Field::Agents;
        drawn(&mut app, 80, 24);
        type_text(&mut app, "ev");
        press(&mut app, leave);

        let screen = drawn(&mut app, 80, 24);

        assert!(screen.contains("EVA") && screen.contains("ENOCH"), "{screen}");
        assert!(!screen.contains("agents › ev"), "{screen}");
    }

    app.compose.field = Field::Agents;
    type_text(&mut app, "ev");
    app.clear_task();

    assert_eq!(app.compose.sidebar.agent_filter, "");
}

/// The check of git is out and in again, sooner than its 5 s.
fn checked(app: &mut App) {
    for _ in 0..200 {
        if app.poll_start_checks() {
            return;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }

    panic!("0 check in 2 s");
}

/// The start of the form's target came back with ERROR.
fn fail(app: &mut App, error: &str) {
    let target = app.target().unwrap();

    app.start_failed(target, error);
}

#[test]
fn a_failed_switch_is_back_in_the_form_with_its_ways_out() {
    let mut app = form("failed", false);
    let repo = app.cfg.repo.clone().unwrap();

    sh(
        &repo,
        "git switch -qc other && echo 2 > a && git commit -qam 2 && echo 3 > a",
    );
    open_repo(&mut app, &repo);

    let main = app
        .repository
        .wheres
        .iter()
        .position(|choice| *choice == super::Where::Branch("main".into()))
        .unwrap();

    app.pick_where(main);
    app.compose.picks = vec!["EVA".into(), "DMON".into()];
    type_text(&mut app, "Fix the webhook retries");

    assert!(matches!(app.target(), Ok(Target::Checkout { switch: true, .. })));

    fail(
        &mut app,
        "error: Your local changes to the following files would be overwritten by checkout:\n\ta\nPlease commit",
    );

    let screen = drawn(&mut app, 160, 45);

    for text in [
        "Fix the webhook retries",
        "EVA leads, DMON joins",
        "✕ branch",
        "main: git would lose local changes in a  ",
        "stash + switch",
        "own worktree",
        "current branch",
    ] {
        assert!(screen.contains(text), "{text}\n{screen}");
    }

    // a narrow form: the text gives way to the ways
    let narrow = drawn(&mut app, 80, 24);

    assert!(
        narrow.contains("stash + switch") && narrow.contains("current branch"),
        "{narrow}"
    );

    // git was just read; the cause goes, the next ctrl+enter reads it again at once
    checked(&mut app);
    sh(&repo, "git checkout -q a");
    send(&mut app);

    assert!(app.outcome.is_none());

    checked(&mut app);

    let screen = drawn(&mut app, 80, 24);

    assert!(!screen.contains('✕'), "{screen}");
}

#[test]
fn another_failure_says_why_and_a_second_try_may_run() {
    let mut app = form("again", false);

    app.compose.picks = vec!["EVA".into()];
    type_text(&mut app, "Fix the webhook retries");
    fail(&mut app, "fatal: disk full");

    let screen = drawn(&mut app, 80, 24);

    assert!(screen.contains("✕ failed    disk full"), "{screen}");

    send(&mut app);

    assert!(matches!(app.outcome, Some(Outcome::New(_))));
}

/// Only an agent that starts can miss a login: a pick of another space is not on the thread.
#[test]
fn a_pick_out_of_reach_has_no_login_warning() {
    let mut app = form("login", true);

    app.home = temp_dir("start-section-login-home");
    app.agent_list.agents[0].space = Some("work".into());
    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    app.compose.picks = vec!["DMON".into()];

    assert_eq!(app.login_warning(), None);

    app.compose.picks.push("EVA".into());

    assert!(app.login_warning().is_some());
}
