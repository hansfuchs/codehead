use super::super::panel::panel_lines;
use super::super::repair::{Threads, gone, main_thread};
use super::super::sandbox::{git, seed};
use super::super::tests::{crew, panel_text, screen};
use super::super::{Coach, MIN_H, MIN_W, Place, Task};
use super::*;
use crate::engine::store;
use crate::screens::start_screen::FormPeek;

fn keys(coach: &Coach) -> Vec<&'static str> {
    coach.steps().iter().map(|step| step.keys).collect()
}

/// A coach whose next task is TASK.
fn coach_at(roles: &[&str], task: Task) -> Coach {
    let mut coach = Coach::new(&crew(roles));

    while let Some(current) = coach.current().filter(|current| *current != task) {
        coach.tick(current);
    }

    assert_eq!(coach.current(), Some(task));

    coach
}

fn form(picks: &[&str], sequences: &[(&str, &str)]) -> FormPeek {
    FormPeek {
        picks: picks.iter().map(ToString::to_string).collect(),
        sequences: sequences
            .iter()
            .map(|(agent, slug)| (agent.to_string(), slug.to_string()))
            .collect(),
        on_agents: true,
        menu: false,
    }
}

/// From any view, in any place, every task says what to press, and the page fits the smallest window.
#[test]
fn every_task_has_steps_from_everywhere_and_its_page_fits() {
    let roles = ["builder", "reviewer"];

    for task in Coach::new(&crew(&roles)).order() {
        let mut coach = coach_at(&roles, task);

        for place in [Place::Main, Place::Other, Place::Form] {
            coach.place = place;
            assert_steps_from_every_view(&mut coach, task);
        }
    }
}

fn assert_steps_from_every_view(coach: &mut Coach, task: Task) {
    for pane in [Pane::Code, Pane::Chat, Pane::Changes, Pane::Merge, Pane::Files] {
        coach.pane = pane;
        let place = coach.place;

        assert!(!coach.steps().is_empty(), "{task:?} in {pane:?}, {place:?}");

        let text = screen(coach, MIN_W, MIN_H).join("\n");

        assert!(text.contains("more:"), "{task:?} in {pane:?}, {place:?}:\n{text}");
    }
}

#[test]
fn stage_starts_with_the_way_back_from_the_code_tab() {
    let mut coach = coach_at(&["builder"], Task::Stage);

    coach.pane = Pane::Code;

    assert_eq!(keys(&coach), [Pane::Changes.f_key(), "←", "↑ ↓", "space", "s"]);

    // each key press on its own row
    let text = panel_text(&coach);

    assert!(
        text.iter().any(|line| line.contains("switch back to the changes view")),
        "{text:?}"
    );
    assert!(
        text.iter()
            .any(|line| line.contains(" space ") && line.contains("select hello.md")),
        "{text:?}"
    );

    coach.pane = Pane::Changes;

    assert_eq!(keys(&coach), ["←", "↑ ↓", "space", "s"]);
}

#[test]
fn the_sequence_quest_needs_an_agent_then_chore() {
    let mut coach = coach_at(&["builder"], Task::Agent);

    coach.place = Place::Form;
    coach.see_form(form(&[], &[]));

    assert_eq!(coach.current(), Some(Task::Agent), "0 pick: 0 step");

    // a sequence on an agent the owner did not pick: 0 step
    coach.see_form(form(&[], &[("ADA", CHORE)]));

    assert_eq!(coach.current(), Some(Task::Agent));

    coach.see_form(form(&["ADA"], &[]));

    assert_eq!(coach.current(), Some(Task::Sequence));
    assert_eq!(keys(&coach), ["↑ ↓", "ctrl+.", "f", "enter"]);
    assert!(coach.hint().is_none());

    // the wrong sequence: 0 step, the panel says why
    coach.see_form(form(&["ADA"], &[("ADA", "audit")]));

    assert_eq!(coach.current(), Some(Task::Sequence));

    let text: String = panel_lines(&coach, 200, 60).iter().map(ToString::to_string).collect();

    assert!(
        text.contains("ADA has the sequence \"audit\": this quest needs \"chore\"."),
        "{text}"
    );

    coach.see_form(form(&["ADA"], &[("ADA", CHORE)]));

    assert_eq!(coach.current(), Some(Task::Start));

    // the pick taken back: its task is open again
    coach.see_form(form(&[], &[("ADA", CHORE)]));

    assert_eq!(coach.current(), Some(Task::Agent));
}

#[test]
fn f9_gets_from_the_first_task_to_the_last() {
    let mut coach = Coach::new(&crew(&["builder", "reviewer"]));

    while coach.skip() {}

    assert_eq!(coach.current(), Some(Task::Leave));
}

#[test]
fn a_discarded_or_unstaged_change_reopens_the_stage_task() {
    let dir = crate::infra::fixture::temp_dir("tcoach");
    let file = dir.join("hello.md");

    std::fs::write(&file, "hello\n").unwrap();
    git(&dir, &["init", "-q", "-b", "main"]).unwrap();
    git(&dir, &["add", "."]).unwrap();
    git(&dir, &["commit", "-q", "-m", "hello"]).unwrap();

    // the change discarded: it is made again
    let mut coach = coach_at(&["builder"], Task::Stage);

    coach.see_repo(&dir);

    assert!(std::fs::read_to_string(&file).unwrap().contains("welcome aboard"));

    git(&dir, &["add", "."]).unwrap();
    coach.repo_at = None;
    coach.see_repo(&dir);

    assert_eq!(coach.current(), Some(Task::Commit));

    git(&dir, &["reset", "-q"]).unwrap();
    coach.repo_at = None;
    coach.see_repo(&dir);

    assert_eq!(coach.current(), Some(Task::Stage));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_deleted_thread_comes_back_and_its_quest_starts_over() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dir = crate::infra::fixture::temp_dir("trepair");
    let crew = crew(&["builder", "reviewer"]);
    let mut coach = coach_at(&["builder", "reviewer"], Task::Watch);

    let mut threads = Threads {
        main: main_thread(&crew, &dir).unwrap(),
        seeded: seed(&dir, "ADA").unwrap(),
        started: None,
    };

    assert!(!threads.broken(&coach));

    let (main, seeded) = (threads.main.clone(), threads.seeded.clone());

    store::delete(&main).unwrap();
    store::delete(&seeded).unwrap();

    assert!(threads.broken(&coach));

    threads.repair(&mut coach, &crew, &dir, &dir).unwrap();

    assert!(!threads.broken(&coach) && !gone(&threads.main) && !gone(&threads.seeded));
    assert_eq!(coach.current(), Some(Task::Mention));

    store::delete(&threads.main).unwrap();
    store::delete(&threads.seeded).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
}
