use super::super::start_screen_tests::{drawn, type_text};
use super::super::start_section_tests::{form, open_repo};
use super::*;
use crate::domain::threads::{Thread, Worktree};
use crate::infra::fixture::sh;

fn line(app: &App, step: Step) -> Option<StartLine> {
    app.start_lines().into_iter().find(|line| line.step == step)
}

#[test]
fn no_agents_yet_offers_to_make_the_1st_one() {
    let mut app = form("line-agents", false);

    app.agent_list.agents.clear();

    let line = line(&app, Step::Agents).unwrap();

    assert!(line.blocks());
    assert_eq!(line.ways, [Way::NewAgent]);
}

#[test]
fn a_space_without_a_login_for_the_agent_stops_the_start() {
    let mut app = form("line-login", true);

    app.task_space.picked = Some("work".into());
    app.sync_task_space();
    app.agent_list.agents[0].harness = "codex".into();
    app.compose.picks = vec!["DMON".into()];

    let open = line(&app, Step::Login("codex")).unwrap();

    assert!(open.blocks());
    assert_eq!(open.ways.last(), Some(&Way::SignIn("codex")));

    app.compose.picks = vec!["EVA".into()];

    assert!(line(&app, Step::Login("claude")).is_none());
}

#[test]
fn another_thread_in_the_same_checkout_is_a_note() {
    let mut app = form("line-shared", false);
    let repo = app.cfg.repo.clone().unwrap();
    let mut thread = Thread {
        title: "Rename the flags".into(),
        state: "open".into(),
        ..Default::default()
    };

    app.compose.picks = vec!["EVA".into()];
    type_text(&mut app, "Fix the webhook retries");

    assert!(line(&app, Step::Shared).is_none());

    app.thread_list.worktrees = Some(vec![Worktree {
        path: repo.display().to_string(),
        branch: "main".into(),
        thread: Some(thread.clone()),
        unpushed: 0,
        when: String::new(),
        linked: false,
        repo: Some(repo.clone()),
    }]);

    let shared = line(&app, Step::Shared).unwrap();

    assert!(!shared.blocks());
    assert_eq!(shared.text, "\"Rename the flags\" works here too");

    thread.state = "archived".into();
    app.thread_list.worktrees.as_mut().unwrap()[0].thread = Some(thread);

    assert!(line(&app, Step::Shared).is_none());
}

#[test]
fn a_new_branch_that_exists_stops_the_start() {
    let mut app = form("line-branch", false);
    let repo = app.cfg.repo.clone().unwrap();

    sh(&repo, "git branch task/taken");
    open_repo(&mut app, &repo);

    let line = app.branch_line(&Ok(Target::NewBranch("task/taken".into()))).unwrap();

    assert!(line.blocks());
    assert_eq!(line.text, "task/taken exists");
    assert!(app.branch_line(&Ok(Target::NewBranch("task/free".into()))).is_none());
}

/// Every check out and in again.
fn check(app: &mut App) {
    app.compose.start.checks.invalidate();

    for _ in 0..200 {
        if app.poll_start_checks() {
            return;
        }

        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

#[test]
fn changes_a_start_stashed_are_offered_on_their_branch_and_come_back() {
    let mut app = form("line-stash", false);
    let repo = app.cfg.repo.clone().unwrap();

    sh(
        &repo,
        "git config user.name t && git config user.email t@t && echo mine > a && echo new > n \
         && git stash push -qu -m 'codehead: main before switch to other'",
    );
    check(&mut app);

    let waiting = line(&app, Step::Stash).unwrap();

    assert!(!waiting.blocks());
    assert_eq!(waiting.text, "2 files of main wait since a start: a, n");

    app.focus_start_line(Step::Stash);
    app.start_key(ratatui::crossterm::event::KeyCode::Enter.into());
    drawn(&mut app, 80, 24);

    assert_eq!(sh(&repo, "cat a n && git stash list"), "mine\nnew\n");

    check(&mut app);

    assert!(line(&app, Step::Stash).is_none());
}

#[test]
fn a_very_narrow_line_shows_the_whole_focused_way() {
    let mut app = form("slim", true);

    type_text(&mut app, "Fix the webhook retries");
    app.focus_start_line(Step::Where);

    let line = app
        .start_lines()
        .into_iter()
        .find(|line| line.step == Step::Where)
        .unwrap();

    for (way, listed) in line.ways.iter().enumerate() {
        app.compose.start.way = way;

        let screen = drawn(&mut app, 40, 24);

        assert!(screen.contains(&listed.label()), "{}\n{screen}", listed.label());
    }
}

/// More lines than rows: they scroll, 0 line is there only for the cursor.
#[test]
fn a_low_form_scrolls_its_lines_in_order() {
    let mut app = form("low", true);

    app.compose.picks = vec!["EVA".into()];
    type_text(&mut app, "Fix the webhook retries");

    let steps: Vec<Step> = app.start_lines().iter().map(|line| line.step).collect();

    for step in steps.clone() {
        app.focus_start_line(step);

        let screen = drawn(&mut app, 80, 12);
        let areas = app.compose.start.areas.iter();
        let shown: Vec<Step> = areas.filter(|(.., way)| way.is_none()).map(|(_, at, _)| *at).collect();

        assert!(shown.len() < steps.len() && shown.contains(&step), "{step:?}\n{screen}");
        assert!(
            steps.windows(shown.len()).any(|part| part == shown),
            "{step:?}\n{screen}"
        );
    }
}
