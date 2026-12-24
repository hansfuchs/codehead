use super::*;

#[test]
fn a_slower_branch_beyond_the_noise_is_a_regression() {
    let base = [1.00, 1.01, 0.99, 1.00];
    let branch = [1.10, 1.11, 1.09, 1.10];

    let (state, _, _, delta, _) = judge(&base, &branch, 3.0);

    assert_eq!(state, State::Fail);
    assert!((delta - 10.0).abs() < 0.01, "{delta}");
}

#[test]
fn a_slower_mean_inside_the_stddevs_passes() {
    let base = [0.90, 1.10, 0.95, 1.05];
    let branch = [0.96, 1.16, 1.01, 1.11];

    let (state, _, _, delta, noise) = judge(&base, &branch, 3.0);

    assert_eq!(state, State::Pass);
    assert!(delta > 3.0, "{delta}");
    assert!(noise > 5.0, "{noise}");
}

#[test]
fn a_change_below_the_threshold_passes_even_outside_the_noise() {
    let base = [1.000, 1.000, 1.000];
    let branch = [1.020, 1.020, 1.020];

    let (state, ..) = judge(&base, &branch, 3.0);

    assert_eq!(state, State::Pass);
}

#[test]
fn badges_read_like_the_spec() {
    let outcome = Outcome {
        name: "parse_large".into(),
        state: State::Pass,
        delta: -4.1,
        noise: 0.8,
        ..Outcome::default()
    };

    let badge = outcome.badge();

    assert_eq!(badge, "bench ✓ parse_large −4.1 % ±0.8");
    assert_eq!(Outcome::skipped("x", "", "", "no").badge(), "bench – x");
}

#[test]
fn empty_samples_skip() {
    let (state, ..) = judge(&[], &[1.0], 3.0);

    assert_eq!(state, State::Skip);
}

#[test]
fn human_units() {
    assert_eq!(human(Metric::Time, 0.0123), "12.3 ms");
    assert_eq!(human(Metric::Time, 2.5), "2.50 s");
    assert_eq!(human(Metric::Size, 2048.0), "2.0 KiB");
    assert_eq!(human(Metric::Memory, 3.0 * 1024.0 * 1024.0), "3.0 MiB");
}

#[test]
fn the_pr_table_has_1_row_per_bench() {
    let ledger = Ledger {
        benches: vec![
            Outcome {
                name: "parse_large".into(),
                state: State::Fail,
                delta: 7.0,
                noise: 0.9,
                base: Stats::of(&[0.010, 0.011]),
                branch: Stats::of(&[0.0107, 0.0117]),
                ..Outcome::default()
            },
            Outcome::skipped("http", "oha", "", "hyperfine not found"),
        ],
        ..Ledger::default()
    };

    let table = pr_rows(&ledger);

    assert!(
        table.contains("| `parse_large` time | 10.5 ms ±0.7 ms | 11.2 ms ±0.7 ms | +7.0 % ±0.9 | ✗ regression |"),
        "{table}"
    );
    assert!(table.contains("– hyperfine not found"), "{table}");
    assert_eq!(pr_rows(&Ledger::default()), "");
}

#[test]
fn a_pipe_or_a_line_break_in_a_note_stays_in_its_cell() {
    let ledger = Ledger {
        benches: vec![Outcome::skipped("size", "x", "", "branch build: a | b\nc")],
        ..Ledger::default()
    };

    assert!(pr_rows(&ledger).contains("– branch build: a \\| b c |\n"));
}
