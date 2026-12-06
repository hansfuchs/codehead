use super::*;

fn log(name: &str, lines: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-landed-log-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.jsonl");

    std::fs::write(&path, lines.join("\n") + "\n").unwrap();

    path
}

fn append(path: &Path, line: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();

    file.write_all(line.as_bytes()).unwrap();
}

/// The edit tools give the thread's files per checkout; a shell write alone: files unknown.
#[test]
fn the_log_gives_the_files_of_each_checkout() {
    let path = log(
        "files",
        &[
            r#"{"ts":1,"agent":"A","kind":"turn_start"}"#,
            r#"{"ts":2,"agent":"A","kind":"tool","id":"t1","name":"Write","input":{"file_path":"/repo/src/a.rs","content":"x"}}"#,
            r#"{"ts":3,"agent":"A","kind":"tool","id":"t2","name":"Read","input":{"file_path":"/repo/src/b.rs"}}"#,
            r#"{"ts":4,"agent":"A","kind":"tool","id":"t3","name":"Bash","input":{"command":"cd /other && sed -i s/a/b/ x.rs"}}"#,
            r#"{"ts":5,"agent":"A","kind":"tool_result","id":"t3","ok":true,"output":"\"kind\":\"tool\""}"#,
        ],
    );
    let mut read = LogRead::default();

    let changed = read.grow(&path);

    assert!(changed);
    assert_eq!(
        read.own(Path::new("/repo")),
        Some(BTreeSet::from(["src/a.rs".to_string()]))
    );
    assert_eq!(
        read.own(Path::new("/other")),
        None,
        "a shell write: which files, unknown"
    );
    assert_eq!(read.own(Path::new("/third")), Some(BTreeSet::new()), "0 write there");
    assert!(!read.grow(&path), "0 new bytes");
}

/// A turn after the landing without a done report opens the thread again; the turn of the commit
/// itself and a done report never do. Only the new bytes of the log are read.
#[test]
fn a_turn_after_the_landing_without_done_reopens() {
    let path = log("turns", &[r#"{"ts":10000,"agent":"A","kind":"turn_start"}"#]);
    let mut read = LogRead::default();

    read.grow(&path);

    assert!(!read.reopened(20_000), "the turn came before the commit");
    assert!(!read.reopened(9_500), "the turn of the commit's own second");

    append(
        &path,
        "{\"ts\":30000,\"agent\":\"A\",\"kind\":\"turn_start\"}\n{\"ts\":31000,\"agent\":\"A\",\"kind\":\"sta",
    );

    assert!(read.grow(&path));
    assert!(read.reopened(20_000), "new work after the commit");

    append(&path, "tus\",\"state\":\"done\",\"note\":\"\"}\n");

    assert!(read.grow(&path), "the cut line, whole now");
    assert!(!read.reopened(20_000), "the agent reported done");

    append(&path, "{\"ts\":40000,\"agent\":\"B\",\"kind\":\"turn_start\"}\n");
    read.grow(&path);

    assert!(read.reopened(20_000), "another agent works on");
}
