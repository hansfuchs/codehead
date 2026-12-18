use super::super::start_lines::{Mark, Step};
use super::super::start_section_tests::{form, marks, started_before};

#[test]
fn a_new_form_has_the_agents_of_the_last_start_in_this_repo() {
    let mut acme = form("last-acme", false);
    let other = form("last-other", false);

    started_before(&mut acme, &["EVA", "DMON"]);

    assert_eq!(acme.compose.picks, ["EVA", "DMON"]);
    assert!(other.compose.picks.is_empty(), "another repo has its own");
}

#[test]
fn nobody_else_leads_when_the_last_lead_is_gone() {
    let mut app = form("last-gone", false);

    started_before(&mut app, &["GONE", "DMON"]);

    assert_eq!(app.compose.picks, [""; 0]);
    assert!(marks(&app).contains(&(Step::Agents, Mark::Open)));

    let line = app.start_lines().remove(0).text;

    assert!(line.contains("gone since the last start here: GONE"), "{line}");
    assert_eq!(app.agent_list.agents[app.compose.pick_cursor].name, "DMON");
}

#[test]
fn a_gone_helper_leaves_the_lead_in_place() {
    let mut app = form("last-helper", false);

    started_before(&mut app, &["EVA", "GONE"]);

    assert_eq!(app.compose.picks, ["EVA"]);
    assert!(marks(&app).contains(&(Step::Agents, Mark::Note)));
}

#[test]
fn an_agent_of_another_space_does_not_come_along() {
    let mut app = form("last-space", true);
    let eva = app
        .agent_list
        .agents
        .iter()
        .position(|agent| agent.name == "EVA")
        .unwrap();

    app.agent_list.agents[eva].space = Some("work".into());
    app.task_space.picked = Some("personal".into());
    app.sync_task_space();
    super::set_last_agents(&app.flow_key(), &["DMON".into(), "EVA".into()]);
    app.pick_last_agents();

    assert_eq!(app.compose.picks, ["DMON"]);

    let said = app
        .start_lines()
        .iter()
        .any(|line| line.text.contains("EVA works in work only"));

    assert!(said);
}
