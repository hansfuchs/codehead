use std::path::PathBuf;

use super::super::start_screen_tests::{dump, key, test_app, type_text};
use super::super::{App, Field, Screen, WhereMenu};
use super::{KeyCode, KeyModifiers};
use crate::domain::issues::Pick;
use crate::infra::trackers::{Issue, Kind};

/// A git repo (TRACKER: with a GitLab tracker: its calls stay off in tests) as the task's repo.
fn app_in_repo(name: &str, tracker: bool) -> (App, PathBuf) {
    let repo = std::env::temp_dir().join(format!("ch-issue-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);

    std::fs::create_dir_all(repo.join(".codehead")).unwrap();

    let init = "git init -q -b main && git config user.email t@t && git config user.name t && git commit -q --allow-empty -m i";

    assert!(
        std::process::Command::new("sh")
            .arg("-c")
            .arg(init)
            .current_dir(&repo)
            .status()
            .unwrap()
            .success()
    );

    if tracker {
        std::fs::write(repo.join(".codehead/tracker.toml"), "[tracker]\nkind = \"gitlab\"\n").unwrap();
    }

    let mut app = test_app();

    app.repository.start_cwd = repo.clone();
    app.set_repo(super::super::repo_pick::Entry {
        name: name.into(),
        path: repo.clone(),
        git: true,
        clone: None,
    });
    app.compose.screen = Screen::Compose;

    (app, repo)
}

fn issue(id: &str, title: &str) -> Issue {
    Issue {
        id: id.into(),
        title: title.into(),
        state: "opened".into(),
        ..Issue::default()
    }
}

#[test]
fn a_tracker_shows_the_issue_row() {
    let (mut plain, plain_repo) = app_in_repo("plain", false);
    let (mut tracked, tracked_repo) = app_in_repo("tracked", true);

    let plain_text = dump(&mut plain, 120, 40);
    let tracked_text = dump(&mut tracked, 120, 40);

    assert!(!plain.issue_row_shown() && tracked.issue_row_shown());
    assert!(!plain_text.contains(" issue "), "{plain_text}");
    assert!(tracked_text.contains(" issue "), "{tracked_text}");
    assert!(tracked_text.contains("enter: pick an issue"), "{tracked_text}");

    let _ = std::fs::remove_dir_all(plain_repo);
    let _ = std::fs::remove_dir_all(tracked_repo);
}

#[test]
fn the_best_match_is_on_top_and_another_repos_list_is_dropped() {
    let (mut app, repo) = app_in_repo("sort", true);
    let list = vec![
        issue("1", "a long crash story with login somewhere"),
        issue("2", "login"),
    ];

    app.issues.list = Some((repo.clone(), Ok(list)));

    assert_eq!(app.issue_rows("login")[0], 1);

    app.issues
        .list_reads
        .request("/other".into(), || (Ok(vec![issue("9", "theirs")]), Vec::new()));
    std::thread::sleep(std::time::Duration::from_millis(50));
    app.poll_issues();

    assert_eq!(app.issue_list().len(), 2);

    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn an_issue_over_a_typed_task_keeps_that_task_as_a_draft() {
    let (mut app, repo) = app_in_repo("keep", true);
    let picked = |id: &str| Pick {
        repo: repo.clone(),
        kind: Kind::Gitlab,
        issue: issue(id, "Crash"),
        comments: Vec::new(),
        task: format!("Crash {id}"),
    };

    app.compose.prompt.set_text("my own task");
    app.apply_issue(picked("1"));
    app.apply_issue(picked("2"));

    let drafts = crate::domain::drafts::load(&app.cfg.drafts, "");

    assert_eq!(app.compose.prompt.text(), "Crash 2");
    assert_eq!(app.compose.picks, ["amon"]);
    assert_eq!(
        drafts.iter().map(|draft| draft.prompt.as_str()).collect::<Vec<_>>(),
        ["my own task"]
    );

    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn a_picked_issue_fills_the_task_and_names_the_branch() {
    let (mut app, repo) = app_in_repo("apply", true);
    let mut linear = issue("ENG-4", "Fix login");

    linear.branch = Some("ana/eng-4-fix-login".into());

    app.apply_issue(Pick {
        repo: repo.clone(),
        kind: Kind::Gitlab,
        issue: issue("12", "Crash on start"),
        comments: Vec::new(),
        task: "Crash on start\n\nIssue: GitLab 12".into(),
    });

    assert_eq!(app.compose.title.text(), "Crash on start");
    assert_eq!(app.compose.prompt.text(), "Crash on start\n\nIssue: GitLab 12");
    assert_eq!(app.issue_branch().as_deref(), Some("task/12-crash-on-start"));
    assert_eq!(app.issue_chip_text().0, "GitLab 12");

    if let Some(pick) = app.issues.pick.as_mut() {
        pick.issue = linear;
    }

    assert_eq!(app.issue_branch().as_deref(), Some("ana/eng-4-fix-login"));

    // ⌫ on the issue row: the pick goes, the branch with it
    app.compose.field = Field::Issue;
    key(&mut app, KeyCode::Backspace, KeyModifiers::NONE);

    assert_eq!((app.issues.pick.is_none(), app.issue_branch()), (true, None));

    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn the_picker_filters_and_marks_issues_with_a_thread() {
    let (mut app, repo) = app_in_repo("picker", true);

    app.issues.list = Some((
        repo.clone(),
        Ok(vec![issue("1", "Login fails"), issue("2", "Dark theme")]),
    ));
    app.issues.with_thread = vec!["2".into()];
    app.issues.menu = Some(WhereMenu {
        cursor: 0,
        offset: 0,
        query: String::new(),
    });

    let text = dump(&mut app, 120, 40);

    assert!(text.contains("● 2 Dark theme"), "{text}");
    assert!(text.contains("  1 Login fails"), "{text}");
    assert!(text.contains("● has thread"), "{text}");

    type_text(&mut app, "dark");

    assert_eq!(app.issue_rows("dark"), [1]);
    assert_eq!(app.issues.menu.as_ref().map(|menu| menu.query.as_str()), Some("dark"));

    key(&mut app, KeyCode::Esc, KeyModifiers::NONE);

    assert!(app.issues.menu.is_none());

    let _ = std::fs::remove_dir_all(repo);
}

#[test]
fn enter_on_the_issue_row_opens_the_picker_and_shows_why_the_read_failed() {
    let (mut app, repo) = app_in_repo("read", true);

    app.compose.field = Field::Issue;
    key(&mut app, KeyCode::Enter, KeyModifiers::NONE);

    let text = dump(&mut app, 120, 40);

    assert!(app.issues.menu.is_some());
    assert!(text.contains("glab: 0 calls in tests"), "{text}");

    let _ = std::fs::remove_dir_all(repo);
}
