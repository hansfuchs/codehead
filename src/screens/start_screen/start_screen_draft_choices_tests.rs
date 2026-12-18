//! A draft brings back all the owner chose for the thread.

use super::start_screen_tests::type_text;
use super::start_section_tests::{form, open_repo};
use super::{App, Where, drafts};
use crate::infra::fixture::sh;

fn choices(app: &App) -> [String; 9] {
    [
        app.compose.title.text(),
        app.compose.prompt.text(),
        app.compose.picks.join(" "),
        format!("{:?}", app.flow_selection.agent_flows),
        format!("{:?}", app.compose.sidebar.device),
        format!("{:?}", app.task_space.picked),
        format!("{:?}", app.issues.pick),
        format!("{:?}", app.repository.wheres[app.repository.where_i]),
        format!("{:?}", app.target()),
    ]
}

#[test]
fn a_draft_brings_back_every_choice() {
    let mut app = form("draft", true);
    let repo = app.cfg.repo.clone().unwrap();

    sh(&repo, "git branch feature");
    open_repo(&mut app, &repo);
    type_text(&mut app, "Fix the webhook retries");
    app.compose.title.set_text("Webhooks");
    app.compose.picks = vec!["EVA".into(), "DMON".into()];
    app.flow_selection
        .agent_flows
        .insert("DMON".into(), ("default".into(), 1));
    app.compose.sidebar.device = Some("off".into());
    app.task_space.pick("work");
    app.issues.pick = Some(crate::domain::issues::Pick {
        repo: repo.clone(),
        kind: crate::infra::trackers::Kind::Github,
        issue: crate::infra::trackers::Issue {
            id: "12".into(),
            ..Default::default()
        },
        comments: Vec::new(),
        task: "#12".into(),
    });

    let feature = app
        .repository
        .wheres
        .iter()
        .position(|choice| *choice == Where::Branch("feature".into()))
        .unwrap();

    app.pick_where(feature);
    let before = choices(&app);

    app.save_draft();

    assert!(app.compose.prompt.text().is_empty() && app.issues.pick.is_none());

    let saved = app
        .draft_selection
        .drafts
        .iter()
        .position(|draft: &drafts::Draft| draft.title == "Webhooks")
        .unwrap();

    app.load_draft(saved);

    assert_eq!(choices(&app), before);
}
