use super::*;

fn run(kind: Kind, state: State) -> Run {
    Run {
        kind,
        state,
        ..Run::default()
    }
}

#[test]
fn row_shows_counts_and_the_delta_to_the_base() {
    let ledger = Ledger {
        runs: vec![
            Run {
                passed: Some(415),
                failed: Some(0),
                ..run(Kind::Test, State::Pass)
            },
            run(Kind::Lint, State::Pass),
            run(Kind::Types, State::Skip),
            Run {
                failed: Some(2),
                ..run(Kind::Secrets, State::Fail)
            },
        ],
        base: Some(BaseRuns {
            commit: "abc".into(),
            runs: vec![Run {
                passed: Some(412),
                ..run(Kind::Test, State::Pass)
            }],
        }),
        ..Ledger::default()
    };

    assert_eq!(ledger.row(), "tests ✓ 415 (+3) · lint ✓ · types – · secrets ✗ 2");
}

#[test]
fn failing_tests_show_failed_of_total_and_a_red_base() {
    let ledger = Ledger {
        runs: vec![Run {
            passed: Some(10),
            failed: Some(2),
            ..run(Kind::Test, State::Fail)
        }],
        base: Some(BaseRuns {
            commit: "abc".into(),
            runs: vec![Run {
                passed: Some(10),
                failed: Some(2),
                ..run(Kind::Test, State::Fail)
            }],
        }),
        ..Ledger::default()
    };

    assert_eq!(ledger.row(), "tests ✗ 2/12 (base ✗ too)");
    assert_eq!(ledger.red().len(), 1);
}

#[test]
fn ledger_survives_a_roundtrip_through_update() {
    let _lock = crate::engine::ENV_LOCK.lock();
    let id = format!("ledger-test-{}", std::process::id());

    // a sandbox reuses pids: a data dir of an earlier run can hold this ledger
    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir(&id));

    update(&id, |ledger| {
        ledger.tree = "t1".into();
        ledger.runs.push(run(Kind::Lint, State::Fail));
    });

    let loaded = load(&id).unwrap();

    assert_eq!(loaded.tree, "t1");
    assert_eq!(loaded.run(Kind::Lint).unwrap().state, State::Fail);
    assert!(!loaded.is_running());
}
