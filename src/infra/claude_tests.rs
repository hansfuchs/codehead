use super::*;

/// 2 copies of 1 session (a resume in another dir): the newer one, not the 1st dir by name.
#[test]
fn session_file_takes_the_newest_copy() {
    let root = std::env::temp_dir().join(format!("codehead-session-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (old, new) = (root.join("-a-codehead-x"), root.join("-b-platform-x"));

    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(new.join("s1.jsonl"), "{}\n").unwrap();
    std::fs::write(old.join("s1.jsonl"), "{}\n").unwrap();
    let past = std::fs::File::options().write(true).open(old.join("s1.jsonl")).unwrap();

    past.set_modified(SystemTime::now() - std::time::Duration::from_secs(3600))
        .unwrap();

    assert_eq!(session_file(&root, "s1"), Some(new.join("s1.jsonl")));
    assert_eq!(session_file(&root, "s2"), None);

    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn last_response_after_last_tool_result() {
    let transcript = [
        r#"{"type":"user","cwd":"/p","gitBranch":"main","message":{"content":"do it"}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"checking"},{"type":"tool_use"}]}}"#,
        r#"{"type":"user","message":{"content":[{"type":"tool_result"}]}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"DONE. part 1"}]}}"#,
        r#"{"type":"assistant","message":{"content":[{"type":"text","text":"part 2"}]}}"#,
        r#"{"type":"ai-title","aiTitle":"Fix it"}"#,
    ]
    .join("\n");
    let mut session = Session::default();

    parse(&transcript, &mut session);

    assert_eq!(session.last, "DONE. part 1\n\npart 2");
    assert_eq!(session.title, "Fix it");
    assert_eq!(session.cwd, "/p");
    assert_eq!(session.branch, "main");
}

/// Live check: `CODEHEAD_THREAD`=<id> cargo test `live_of_thread` -- --ignored --nocapture
#[test]
#[ignore = "requires CODEHEAD_THREAD with a live Claude session"]
fn live_of_thread() {
    let id = std::env::var("CODEHEAD_THREAD").unwrap();
    let session = of_thread(&id, "live").expect("0 responses");

    println!(
        "{}\n{}",
        session.path.display(),
        session.last.chars().take(300).collect::<String>()
    );
}

/// A thread moved to another work dir: the session's newest transcript goes into the project dir
/// of the new one (`--resume` looks there); once there, 0 copy again.
#[test]
fn carry_session_copies_the_newest_transcript_to_the_new_work_dir() {
    let base = std::env::temp_dir().join(format!("codehead-carry-session-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let (root, work) = (base.join("projects"), base.join("new work"));

    std::fs::create_dir_all(&work).unwrap();
    let old = root.join("-old-dir");

    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("s1.jsonl"), "{\"type\":\"user\"}\n").unwrap();
    let real = std::fs::canonicalize(&work).unwrap();
    let project = project_dir(&root, &real).unwrap();

    assert!(!project.to_string_lossy().contains(' '), "{}", project.display());

    let copied = carry_session(&root, &[], "s1", &work);

    assert_eq!(copied, Ok(true));
    assert_eq!(
        std::fs::read_to_string(project.join("s1.jsonl")).unwrap(),
        "{\"type\":\"user\"}\n"
    );
    assert_eq!(session_file(&root, "s1"), Some(project.join("s1.jsonl")));

    // the old transcript stays; a 2nd spawn there: 0 copy, 0 transcript: 0 copy
    assert!(old.join("s1.jsonl").is_file());
    assert_eq!(carry_session(&root, &[], "s1", &work), Ok(false));
    assert_eq!(carry_session(&root, &[], "gone", &work), Ok(false));

    std::fs::remove_dir_all(&base).unwrap();
}

/// Claude Code's project dir: each char but a letter or digit as `-`; past 200 chars: None.
#[test]
fn project_dir_names_the_dir_like_claude_code() {
    let root = Path::new("/r");

    assert_eq!(
        project_dir(root, Path::new("/Users/a/.local/x_y")),
        Some(PathBuf::from("/r/-Users-a--local-x-y"))
    );
    assert_eq!(project_dir(root, &PathBuf::from(format!("/{}", "a".repeat(200)))), None);
}
