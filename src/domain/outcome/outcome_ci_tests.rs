use super::{Job, Seen, jobs};

#[test]
fn the_table_of_checks_is_read_with_times_and_links() {
    let output = "rust macos\tfail\t6m40s\thttps://x/1\nsite\tpass\t55s\thttps://x/2\nperf\tpending\t0\thttps://x/3\n";

    let found = jobs(output);

    assert_eq!(
        found[0],
        Job {
            name: "rust macos".into(),
            seen: Seen::Red,
            secs: 400,
            url: "https://x/1".into()
        }
    );
    assert_eq!((found[1].seen, found[1].secs), (Seen::Green, 55));
    assert_eq!((found[2].seen, found[2].secs), (Seen::Waits, 0));
}

#[test]
fn a_watched_run_keeps_what_it_printed_last() {
    let found = jobs("* rust ubuntu (ID 7)\n✓ rust ubuntu in 5m12s (ID 7)\nX site in 1h2m (ID 8)\n");

    let told: Vec<_> = found
        .iter()
        .map(|job| (job.name.as_str(), job.seen, job.secs))
        .collect();

    assert_eq!(told, [("rust ubuntu", Seen::Green, 312), ("site", Seen::Red, 3720)]);
}

#[test]
fn other_output_has_no_jobs() {
    assert_eq!(jobs("total 12\n-rw-r--r-- file\npass the salt\n"), []);
}

/// 2 workflows with a job of 1 name: the passed one never hides the failed one.
#[test]
fn jobs_of_1_name_in_2_workflows_both_show() {
    let output = "test\tfail\t1m2s\thttps://github.com/o/r/actions/runs/1/job/1\t\n\
                  test\tpass\t50s\thttps://github.com/o/r/actions/runs/2/job/2\t\n";

    let seen: Vec<Seen> = jobs(output).into_iter().map(|job| job.seen).collect();

    assert_eq!(seen, [Seen::Red, Seen::Green]);
}
