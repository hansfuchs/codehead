use super::*;

fn files() -> Vec<FileDiff> {
    crate::features::changes::parse(
        "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,2 +1,2 @@ fn main\n a\n-b\n+c\n",
    )
}

#[test]
fn prompt_has_new_side_numbers() {
    let text = prompt(&files());

    assert!(
        text.contains("## src/a.rs\n@@ fn main\n   1| a\n    |-b\n   2|+c\n"),
        "{text}"
    );
}

#[test]
fn parse_keeps_known_files_critical_first() {
    let data = json!({"findings": [
        {"file": "src/a.rs", "line": 2, "severity": "minor", "title": "t1", "body": "b1"},
        {"file": "nope.rs", "line": 1, "severity": "critical", "title": "x", "body": "x"},
        {"file": "src/a.rs", "line": 0, "severity": "critical", "title": "t2\nnote", "body": "b2"}
    ]});
    let findings = parse(&data, &files()).unwrap();

    assert_eq!(findings.len(), 2);
    assert_eq!((findings[0].title.as_str(), findings[0].line), ("t2", 1));
    assert_eq!(as_comment(&findings[1]), "[minor] t1: b1");
}

/// Live: `CODEHEAD_REVIEW`=<spec> `CODEHEAD_REVIEW_DIR`=<repo> cargo test `review_live` -- --ignored --nocapture
#[test]
#[ignore = "requires a live reviewer"]
fn review_live() {
    let dir = std::path::PathBuf::from(std::env::var("CODEHEAD_REVIEW_DIR").unwrap());
    let changes = crate::domain::changes::load(&dir).unwrap();
    let by = crate::engine::side_jobs::runner(crate::engine::side_jobs::Job::Review)
        .unwrap()
        .expect("a reviewer");
    let review = run("review-live-0000", &dir, &changes.files, &by).unwrap();

    for finding in &review.findings {
        println!(
            "{}:{} [{}] {}: {}",
            finding.file, finding.line, finding.severity, finding.title, finding.body
        );
    }

    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("review-live-0000"));
}
