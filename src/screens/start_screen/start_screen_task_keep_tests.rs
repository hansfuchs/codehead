use super::start_screen_tests::{dump, key, test_app, type_text};
use super::{App, Field, Outcome, Screen, Target, Where};
use crate::domain::drafts;
use crate::infra::fixture::{sh, temp_dir};
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use std::path::{Path, PathBuf};

fn repo(tag: &str) -> PathBuf {
    let dir = temp_dir(&format!("task-keep-{tag}"));

    sh(
        &dir,
        "git init -q -b main && git config user.email t@t && git config user.name t && git commit -q --allow-empty -m i",
    );

    dir
}

fn on_repo(app: &mut App, repo: &Path) {
    app.set_repo(super::repo_pick::Entry {
        name: "repo".into(),
        path: repo.to_path_buf(),
        git: true,
        clone: None,
    });
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
}

fn toast(app: &App) -> String {
    app.overlays.toast.as_ref().map_or_default(|(text, _, _)| text.clone())
}

#[test]
fn a_loaded_draft_brings_its_repo_and_its_branch() {
    let (first, second) = (repo("first"), repo("second"));
    let mut app = test_app();

    sh(&first, "git branch feat/x");
    on_repo(&mut app, &first);

    app.repository.where_i = app
        .repository
        .wheres
        .iter()
        .position(|choice| *choice == Where::Branch("feat/x".into()))
        .unwrap();
    type_text(&mut app, "in the first repo");

    assert!(app.new_task());

    on_repo(&mut app, &second);
    app.load_draft(0);

    assert_eq!(app.cfg.repo.as_deref(), Some(first.as_path()));
    assert_eq!(
        app.repository.wheres[app.repository.where_i],
        Where::Branch("feat/x".into())
    );

    // the branch goes: the default place, and a toast that says so
    assert!(app.new_task());

    sh(&first, "git branch -D feat/x");
    on_repo(&mut app, &first);
    app.repository.where_i = 1;
    app.load_draft(0);

    assert_eq!(app.repository.where_i, 0);
    assert!(toast(&app).contains("feat/x"), "{}", toast(&app));
}

#[test]
fn a_task_that_cannot_be_written_stays_on_screen() {
    let mut app = test_app();
    let file = temp_dir("task-keep-disk").join("file");

    std::fs::write(&file, "").unwrap();
    app.compose.screen = Screen::Compose;
    app.compose.field = Field::Prompt;
    app.cfg.drafts = file.join("drafts");
    type_text(&mut app, "a");

    assert!(toast(&app).contains("draft not saved"), "{}", toast(&app));

    // 1 toast per error, not 1 per key
    app.overlays.toast = None;
    type_text(&mut app, "bc");

    assert!(app.overlays.toast.is_none());
    assert!(!app.new_task());
    assert_eq!(app.compose.prompt.text(), "abc");
    assert!(toast(&app).contains("draft not saved"));

    // the disk is back: the next key writes it
    app.cfg.drafts = temp_dir("task-keep-disk-back");
    type_text(&mut app, "d");

    assert_eq!(drafts::load(&app.cfg.drafts, "")[0].prompt, "abcd");
}

#[test]
fn a_draft_open_in_another_codehead_loads_as_a_copy() {
    let mut app = test_app();

    // pid 1 always runs, and never is this test
    let open = drafts::Draft {
        id: "5-1-0".into(),
        prompt: "theirs".into(),
        ..Default::default()
    };
    let kept = drafts::Draft {
        id: "6-1-0".into(),
        prompt: "kept".into(),
        kept: true,
        ..Default::default()
    };

    app.draft_selection.drafts = vec![open, kept];
    app.load_draft(0);

    assert_eq!(app.compose.prompt.text(), "theirs");
    assert_ne!(app.draft_selection.draft_id, "5-1-0");

    app.draft_selection.drafts = vec![drafts::Draft {
        id: "6-1-0".into(),
        prompt: "kept".into(),
        kept: true,
        ..Default::default()
    }];
    app.load_draft(0);

    assert_eq!(app.draft_selection.draft_id, "6-1-0");
}

#[test]
fn a_task_of_the_merge_tab_leaves_the_typed_one_as_a_draft() {
    let mut app = test_app();

    app.compose.title.set_text("Mine");
    app.compose.prompt.set_text("my own task");
    app.merge_out(crate::screens::merge::merge_tab::Out::Compose("review PR 7".into()));

    assert_eq!(app.compose.prompt.text(), "review PR 7");
    assert_eq!(app.compose.title.text(), "");
    assert_eq!(drafts::load(&app.cfg.drafts, "")[0].prompt, "my own task");
}

#[test]
fn a_started_task_leaves_no_pick_behind() {
    let mut app = test_app();

    app.cfg.branch = Some("feat/x".into());
    app.compose.sidebar.device = Some("os".into());
    app.sequence_selection
        .agent_sequences
        .insert("amon".into(), ("ship".into(), 2));
    app.clear_task();

    assert_eq!(app.cfg.branch, None);
    assert_eq!(app.compose.sidebar.device, None);
    assert!(app.sequence_selection.agent_sequences.is_empty());
}

#[test]
fn a_picked_place_wins_over_the_branch_flag() {
    let mut app = test_app();

    on_repo(&mut app, &repo("flag"));
    app.cfg.branch = Some("feat/x".into());

    assert!(matches!(app.target(), Ok(Target::Branch(branch)) if branch == "feat/x"));

    app.pick_where(0);

    assert!(matches!(app.target(), Ok(Target::Worktree { .. })));
}

#[test]
fn a_checkout_that_is_gone_stops_the_start() {
    let mut app = test_app();

    on_repo(&mut app, &repo("gone"));
    app.repository.wheres.push(Where::Branch("feat/x".into()));
    app.repository
        .checkouts
        .insert("feat/x".into(), "/nowhere/feat-x".into());
    app.repository.where_i = app.repository.wheres.len() - 1;
    app.compose.prompt.set_text("go");
    app.start();

    assert!(app.outcome.is_none());
    assert!(toast(&app).contains("/nowhere/feat-x is gone"), "{}", toast(&app));
}

#[test]
fn an_agent_of_another_space_starts_nothing() {
    let mut app = test_app();

    app.agent_list.agents[0].space = Some("work".into());
    on_repo(&mut app, &repo("other-space"));
    app.task_space.set_spaces(vec![crate::domain::spaces::Space {
        id: "personal".into(),
        name: "personal".into(),
        ..Default::default()
    }]);
    app.task_space.picked = Some("personal".into());
    app.compose.prompt.set_text("go");
    app.start();

    assert!(app.outcome.is_none());
    assert!(toast(&app).contains("pick an agent"), "{}", toast(&app));
}

#[test]
fn a_dry_start_still_hands_over_the_task() {
    let mut app = test_app();

    app.cfg.dry = true;
    app.compose.prompt.set_text("go");
    app.start();

    assert!(matches!(app.outcome, Some(Outcome::New { .. })));
}

#[test]
fn the_badges_number_the_agents_as_they_start() {
    let mut app = test_app();
    let mut second = app.agent_list.agents[0].clone();

    second.name = "baal".into();
    app.agent_list.agents.push(second);
    app.compose.picks = vec!["baal".into(), "amon".into()];

    assert_eq!(app.start_order("amon"), Some(0));
    assert_eq!(app.start_order("baal"), Some(1));
    assert_eq!(app.start_order("zepar"), None);
}

#[test]
fn a_header_tab_closes_the_drafts_menu() {
    let mut app = test_app();

    app.draft_selection.drafts_menu = Some((0, 0));
    app.switch_tab(super::Tab::Merge);

    assert!(app.draft_selection.drafts_menu.is_none());
}

#[test]
fn a_paste_goes_to_the_open_picker() {
    let mut app = test_app();

    on_repo(&mut app, &repo("paste"));
    app.open_repo_pick();
    app.paste("aud\n");
    key(&mut app, KeyCode::Char('u'), KeyModifiers::NONE);
    key(&mut app, KeyCode::Char('w'), KeyModifiers::NONE);

    assert_eq!(app.compose.prompt.text(), "");
    assert!(dump(&mut app, 120, 40).contains("auduw"));

    key(&mut app, KeyCode::Char('u'), KeyModifiers::CONTROL);

    assert!(!dump(&mut app, 120, 40).contains("auduw"));
}

#[test]
fn a_report_waits_while_the_agent_form_is_open() {
    let mut app = test_app();

    app.jobs.request(1, || super::Job::AgentDeleted(Vec::new()));
    app.overlays.modal = Some(super::Modal::Agent(Box::new(super::AgentForm::new(None, &[], None))));
    std::thread::sleep(std::time::Duration::from_millis(50));
    app.tick();

    assert!(matches!(app.overlays.modal, Some(super::Modal::Agent(_))));

    app.overlays.modal = None;
    app.tick();

    assert!(matches!(app.overlays.modal, Some(super::Modal::Info { .. })));
}
