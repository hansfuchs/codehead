use super::*;

fn fixture(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-monitor-output-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_background_result_names_its_output_file() {
    let result = "Command running in background with ID: b1. Output is being written to: /tmp/claude-1000/-a/sid/tasks/b1.output. You will be notified when it completes.";

    assert_eq!(
        named_output(result).as_deref(),
        Some("/tmp/claude-1000/-a/sid/tasks/b1.output")
    );
    assert_eq!(
        named_output("Output is being written to: /tmp/job").as_deref(),
        Some("/tmp/job")
    );
    assert_eq!(named_output("Monitor started (task m1, expires in 30m)"), None);
}

#[test]
fn a_monitor_task_output_is_found_by_session_and_task_id() {
    let root = fixture("find");
    let tasks = root.join("claude-1000/-home-me-repo/sid-1/tasks");

    std::fs::create_dir_all(&tasks).unwrap();
    std::fs::write(tasks.join("m1.output"), "event\n").unwrap();

    let found = task_output(std::slice::from_ref(&root), "sid-1", "m1");

    assert_eq!(found, Some(tasks.join("m1.output")));
    assert_eq!(task_output(std::slice::from_ref(&root), "sid-1", "m2"), None);
    assert_eq!(task_output(std::slice::from_ref(&root), "sid-2", "m1"), None);

    // an id with a path of its own: never followed
    assert_eq!(task_output(std::slice::from_ref(&root), "sid-1", "../tasks/m1"), None);

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn a_sandboxed_agents_own_temp_dir_is_a_root() {
    let own = std::env::temp_dir().join(format!("codehead-roots{}-ada", std::process::id()));

    std::fs::create_dir_all(&own).unwrap();

    let roots = temp_roots(&format!("roots{}", std::process::id()));

    assert!(roots.contains(&std::env::temp_dir()));
    assert!(roots.contains(&own));

    std::fs::remove_dir_all(own).unwrap();
}

#[test]
fn tail_reads_only_the_end_from_a_whole_line() {
    let root = fixture("tail");
    let path = root.join("big.output");
    let text: String = (0..20_000).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n") + "\n";

    std::fs::write(&path, &text).unwrap();

    let end = tail(&path, 1024).unwrap();

    assert_eq!(end.size, text.len() as u64);
    assert!(end.text.len() <= 1024);
    assert!(end.text.starts_with("line "), "{:?}", &end.text[..12]);
    assert!(end.text.ends_with("line 19999\n"));

    let whole = tail(&path, u64::MAX).unwrap();

    assert_eq!(whole.text, text);
    assert_eq!(tail(&root.join("none.output"), 1024), None);
    assert_eq!(tail(&root, 1024), None);

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn the_file_a_tail_follows_is_the_target() {
    let followed = |command| followed_file(command);

    assert_eq!(
        followed("tail -n 0 -F /tmp/demo.log | grep --line-buffered -E 'mp4|Error'").as_deref(),
        Some("/tmp/demo.log")
    );
    assert_eq!(
        followed("tail -f smoke.log | grep result").as_deref(),
        Some("smoke.log")
    );
    assert_eq!(
        followed("cd repo && tail -fn 5 \"logs/ci.log\"").as_deref(),
        Some("logs/ci.log")
    );
    assert_eq!(followed("tail --follow=name -n0 out.txt").as_deref(), Some("out.txt"));

    // 0 follow, a path of the shell's, 0 file, 0 tail
    assert_eq!(followed("tail -n 5 smoke.log"), None);
    assert_eq!(followed("tail -f $LOG | grep x"), None);
    assert_eq!(followed("job | tail -f | grep x"), None);
    assert_eq!(followed("gh run watch"), None);
}

#[test]
fn a_followed_path_resolves_against_the_work_dir() {
    let dir = Path::new("/repo/work");

    assert_eq!(resolve(dir, "smoke.log"), "/repo/work/smoke.log");
    assert_eq!(resolve(dir, "/tmp/demo.log"), "/tmp/demo.log");
    assert!(resolve(dir, "~/x.log").ends_with("/x.log"));
    assert!(!resolve(dir, "~/x.log").starts_with("/repo/work"));
}
