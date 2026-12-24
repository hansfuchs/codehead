use super::*;
use crate::infra::fixture::sh;

fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-edits-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t && printf 'a\\nb\\nc\\nd\\ne\\n' > x.txt && echo .env > .gitignore && git add -A && git commit -qm init",
    );
    dir
}

#[test]
fn tree_leaves_the_index_alone_and_sees_untracked_files() {
    let dir = repo("tree");
    let t0 = tree(&dir).unwrap();

    std::fs::write(dir.join("new.txt"), "hi\n").unwrap();
    std::fs::write(dir.join(".env"), "SECRET=1\n").unwrap();
    let t1 = tree(&dir).unwrap();

    assert_ne!(t0, t1);

    // 0 staged files: the real index did not change
    assert_eq!(
        git(&dir, &["diff", "--cached", "--name-only"], None).unwrap().trim(),
        ""
    );

    let names = git(&dir, &["diff", "--name-only", &t0, &t1], None).unwrap();

    assert!(names.contains("new.txt") && !names.contains(".env"), "{names}");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn files_have_new_side_ranges_and_tags() {
    let diff = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -3,2 +3,3 @@\n-a\n-b\n+a\n+b\n+c\n@@ -10 +11,0 @@\n-gone\ndiff --git a/n.rs b/n.rs\n--- /dev/null\n+++ b/n.rs\n@@ -0,0 +1,2 @@\n+1\n+2\n";
    let parsed = files(diff);

    assert_eq!(parsed.len(), 2);
    assert_eq!(
        (parsed[0].ranges.clone(), parsed[0].add, parsed[0].del),
        (vec![(3, 5), (11, 11)], 3, 3)
    );
    assert_eq!(parsed[0].label(), "x.rs:3-5, 11 (+3 −3)");
    assert_eq!(parsed[1].label(), "n.rs (new)");
}

#[test]
fn owner_and_other_agent_edits_reach_the_agent_its_own_do_not() {
    let dir = repo("note");
    let mut log = Vec::new();
    let t0 = tree(&dir).unwrap();

    // ada's turn: edits line 2
    sh(&dir, "printf 'a\\nB\\nc\\nd\\ne\\n' > x.txt");
    let t1 = tree(&dir).unwrap();

    log.push(Change {
        ts: 10,
        by: Some("ada".into()),
        from: t0,
        to: t1.clone(),
    });

    // the owner, between turns: line 4, a new file
    sh(&dir, "printf 'a\\nB\\nc\\nD\\ne\\n' > x.txt && echo hi > y.txt");
    let t2 = tree(&dir).unwrap();

    log.push(Change {
        ts: 20,
        by: None,
        from: t1,
        to: t2.clone(),
    });

    // bob's turn: line 5
    sh(&dir, "printf 'a\\nB\\nc\\nD\\nE\\n' > x.txt");
    let t3 = tree(&dir).unwrap();

    log.push(Change {
        ts: 30,
        by: Some("bob".into()),
        from: t2,
        to: t3,
    });
    let diff_note = note(&dir, &log, 10, "ada", Mode::Diff).unwrap();

    assert!(
        diff_note.text.contains("owner:\n- x.txt:4 (+1 −1)\n- y.txt (new)\n"),
        "{}",
        diff_note.text
    );
    assert!(
        diff_note.text.contains("@bob:\n- x.txt:5 (+1 −1)"),
        "{}",
        diff_note.text
    );
    assert!(!diff_note.text.contains("@ada"), "own edits: 0\n{}", diff_note.text);
    assert!(
        diff_note.text.contains("```diff") && diff_note.text.contains("+D"),
        "{}",
        diff_note.text
    );
    assert_eq!(
        diff_note.summary,
        "owner: x.txt:4 (+1 −1), y.txt (new) · @bob: x.txt:5 (+1 −1)"
    );

    // files mode: 0 diff
    let files_note = note(&dir, &log, 10, "ada", Mode::Files).unwrap();

    assert!(!files_note.text.contains("```diff"), "{}", files_note.text);

    // 0 changes after its turn: 0 note
    assert!(note(&dir, &log, 30, "ada", Mode::Diff).is_none());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn owner_spans_are_the_gaps_with_0_agents_at_work() {
    let mut state = State::default();

    let by = |state: &State| {
        state
            .log
            .iter()
            .map(|change| {
                (
                    change.by.clone().unwrap_or_else(|| "owner".into()),
                    change.from.clone(),
                    change.to.clone(),
                )
            })
            .collect::<Vec<_>>()
    };

    // ada: t0 → t1; the owner: t1 → t2; ada again
    state.start("t0".into(), 1, "ada", false);
    state.end("t1".into(), 2, "ada", true);
    state.start("t2".into(), 3, "ada", false);

    assert_eq!(
        by(&state),
        [
            ("ada".into(), "t0".into(), "t1".into()),
            ("owner".into(), "t1".into(), "t2".into())
        ]
    );

    // bob starts while ada works: 0 owner span; ada ends while bob works: 0 quiet tree
    state.start("t3".into(), 4, "bob", true);
    state.end("t4".into(), 5, "ada", false);

    assert_eq!(state.quiet, None);

    // bob ends, all idle: the next start (same tree) adds 0 owner span
    state.end("t5".into(), 6, "bob", true);
    state.start("t5".into(), 7, "ada", false);

    assert_eq!(by(&state).len(), 4, "{:?}", by(&state));
    assert_eq!(state.seen.get("bob"), Some(&6));
}

#[test]
fn whitespace_only_edits_make_no_note() {
    let dir = repo("ws");
    let t0 = tree(&dir).unwrap();

    sh(&dir, "printf 'a  \\nb\\nc\\nd\\ne\\n' > x.txt");
    let t1 = tree(&dir).unwrap();
    let log = vec![Change {
        ts: 20,
        by: None,
        from: t0,
        to: t1,
    }];

    assert!(note(&dir, &log, 10, "ada", Mode::Diff).is_none());

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn changed_paths_lists_the_files_between_2_trees() {
    let dir = repo("paths");
    let t0 = tree(&dir).unwrap();

    sh(&dir, "mkdir -p src && echo hi > 'src/a b.rs' && rm x.txt");
    let t1 = tree(&dir).unwrap();

    let changed = changed_paths(&dir, &t0, &t1);
    let same = changed_paths(&dir, &t1, &t1);

    assert_eq!(changed, ["src/a b.rs", "x.txt"]);
    assert_eq!(same, Vec::<String>::new());

    let _ = std::fs::remove_dir_all(dir);
}

/// A removed SQL comment `-- x` is a deletion, no header.
#[test]
fn a_removed_comment_with_dashes_counts() {
    let diff =
        "diff --git a/q.sql b/q.sql\n--- a/q.sql\n+++ b/q.sql\n@@ -2 +1,0 @@\n--- old note\n@@ -5 +4 @@\n-a\n+++ b\n";
    let parsed = files(diff);

    assert_eq!(parsed.len(), 1);
    assert_eq!((parsed[0].add, parsed[0].del), (1, 2));
    assert_eq!(parsed[0].label(), "q.sql:1, 4 (+1 −2)");
}
