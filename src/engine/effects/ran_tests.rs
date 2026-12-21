use serde_json::json;

use super::super::{Effects, RAN_NOTES, Site};
use crate::engine::store::Kind;
use crate::engine::store::effect::Effect;
use crate::infra::stand_in::Note;

fn site(id: &str) -> Site<'_> {
    Site {
        id,
        dirs: &[],
        busy: &[],
    }
}

fn call(effects: &mut Effects, id: &str, command: &str) {
    call_in(THREAD, effects, id, command);
}

fn call_in(thread: &str, effects: &mut Effects, id: &str, command: &str) {
    let kind = Kind::Tool {
        id: id.into(),
        name: "Bash".into(),
        input: json!({ "command": command }),
    };

    effects.event(&site(thread), "ada", &kind);
}

fn end(effects: &mut Effects, id: &str) -> Option<Effect> {
    let kind = Kind::ToolResult {
        id: id.into(),
        ok: true,
        output: String::new(),
    };

    effects.event(&site(THREAD), "ada", &kind).pop()
}

const THREAD: &str = "ran-tests";

/// The stand-in's notes of agent ada, as it writes them: the inner run ends first.
fn saw(notes: &[(&str, u32, Option<u32>, i32)]) {
    saw_in(THREAD, notes);
}

fn saw_in(thread: &str, notes: &[(&str, u32, Option<u32>, i32)]) {
    let dir = crate::engine::harness::private_temp_of(thread, "ada").unwrap();
    let now = crate::engine::now_ms();

    let lines: Vec<String> = notes
        .iter()
        .map(|(words, pid, parent, code)| {
            let note = Note {
                words: words.split(' ').map(String::from).collect(),
                dir: "/repo".into(),
                started: now,
                ended: now + 1,
                code: Some(*code),
                pid: *pid,
                parent: *parent,
            };

            serde_json::to_string(&note).unwrap() + "\n"
        })
        .collect();

    std::fs::write(dir.join(RAN_NOTES), lines.concat()).unwrap();
}

#[test]
fn a_call_gets_what_ran_in_it_and_an_inner_run_knows_its_outer_one() {
    let mut effects = Effects::default();

    effects.event(&site(THREAD), "ada", &Kind::TurnStart);
    call(&mut effects, "1", "just check 2>&1 | tail");
    saw(&[("cargo clippy", 11, Some(10), 0), ("just check", 10, None, 1)]);

    let effect = end(&mut effects, "1").expect("an effect with the runs");

    assert_eq!(effect.ran.len(), 2);
    assert_eq!(effect.ran[0].inside, Some(1), "clippy ran inside just");
    assert_eq!(effect.ran[1].code, Some(1));

    // 2 calls run cargo at once: neither gets the run
    effects.event(&site(THREAD), "ada", &Kind::TurnStart);
    call(&mut effects, "2", "cargo test");
    call(&mut effects, "3", "timeout 60 cargo test");
    saw(&[("cargo test", 12, None, 0)]);

    let effect = end(&mut effects, "2");

    assert!(effect.is_none(), "{effect:?}");
}

#[test]
fn calls_the_turn_cut_keep_what_ran_in_them() {
    let mut effects = Effects::default();

    let thread = "ran-cut-tests";

    effects.event(&site(thread), "ada", &Kind::TurnStart);
    call_in(thread, &mut effects, "4", "just check");
    call_in(thread, &mut effects, "5", "make docs");
    saw_in(thread, &[("just check", 20, None, 1), ("make docs", 21, None, 0)]);

    let mut cut: Vec<(String, usize)> = effects
        .event(&site(thread), "ada", &Kind::Leave)
        .into_iter()
        .map(|effect| (effect.id, effect.ran.len()))
        .collect();

    cut.sort();

    assert_eq!(cut, [("4".to_string(), 1), ("5".to_string(), 1)]);
}
