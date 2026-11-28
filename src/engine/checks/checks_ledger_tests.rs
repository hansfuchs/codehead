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

/// A red repro with failed tests counted reproduces; red with 0 counted did not build there.
#[test]
fn repro_badges_tell_a_failed_test_from_a_failed_build() {
    let repro = |failed: Option<u64>, state: State| Ledger {
        repro: Some(Run {
            failed,
            ..run(Kind::Test, state)
        }),
        ..Ledger::default()
    };

    assert_eq!(repro(Some(1), State::Fail).row(), "repro ✓");
    assert_eq!(repro(None, State::Fail).row(), "repro ? (0 test ran on base)");
    assert_eq!(repro(Some(0), State::Pass).row(), "repro ✗ (pass on base)");
}

#[test]
fn skipped_tests_show_their_count_and_the_first_reason() {
    let run = Run {
        passed: Some(12),
        skips: vec!["0 bwrap here".into(), "0 bwrap here".into()],
        ..run(Kind::Test, State::Pass)
    };

    let badge = run.badge();

    assert_eq!(badge, "tests ✓ 12 (2 skipped: 0 bwrap here)");
}
