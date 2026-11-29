use super::*;

fn checkout() -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-workers-{}", crate::engine::new_id()));

    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("src/a.rs"),
        "fn one() {}\n\nconst LIMIT: usize = 40;\nfn two() {}\n",
    )
    .unwrap();
    dir
}

/// A quote counts near its line (± 3), whitespace aside; a wrong quote or place does not.
#[test]
fn quotes_are_checked_against_the_file() {
    let dir = checkout();

    assert_eq!(quote_holds(&dir, "src/a.rs:3", "const  LIMIT: usize = 40;"), Some(true));
    assert_eq!(quote_holds(&dir, "src/a.rs:1", "const LIMIT"), Some(true));
    assert_eq!(quote_holds(&dir, "src/a.rs:3", "const LIMIT: usize = 60;"), Some(false));
    assert_eq!(quote_holds(&dir, "src/gone.rs:3", "x"), None);
    assert_eq!(quote_holds(&dir, "src/a.rs", "x"), None);
}

/// The rendered report marks each citation and counts the checked ones.
#[test]
fn the_report_marks_each_citation() {
    let dir = checkout();
    let brief = Brief {
        objective: "find the limit".into(),
        ..Brief::default()
    };
    let report = Report {
        answers: vec![
            Answer {
                question: 1,
                claim: "the limit is 40".into(),
                at: "src/a.rs:3".into(),
                quote: "const LIMIT: usize = 40;".into(),
                mark: "verified".into(),
            },
            Answer {
                question: 2,
                claim: "made up".into(),
                at: "src/a.rs:2".into(),
                quote: "fn three()".into(),
                mark: "inferred".into(),
            },
        ],
        not_found: vec![NotFound {
            question: 3,
            searched: vec!["rg moon src".into()],
        }],
        files_read: vec!["src/a.rs".into()],
    };

    let text = render(1, &brief, &report, &dir);

    assert!(
        text.contains("Q1 `src/a.rs:3` (verified, checked): the limit is 40"),
        "{text}"
    );
    assert!(text.contains("Q2 `src/a.rs:2` (inferred, QUOTE NOT FOUND)"), "{text}");
    assert!(text.contains("Q3 not found · searched: rg moon src"), "{text}");
    assert!(text.contains("citations: 1/2 checked"), "{text}");
}

/// `>split task` gives its task; `>splitter`, other text: none.
#[test]
fn split_task_reads_the_command() {
    assert_eq!(split_task(">split  map the cost box"), Some("map the cost box".into()));
    assert_eq!(split_task(">splitter"), None);
    assert_eq!(split_task("split it"), None);
    assert!(split_prompt("x").contains("[codehead split]"));
}
