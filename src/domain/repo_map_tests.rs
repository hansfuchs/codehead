use super::*;

const TAGS: &str = r#"{"_type": "tag", "name": "Host", "path": "src/host.rs", "line": 3, "kind": "struct"}
{"_type": "tag", "name": "id", "path": "src/host.rs", "line": 4, "kind": "field", "scope": "Host"}
{"_type": "tag", "name": "run", "path": "src/host.rs", "line": 9, "kind": "function"}
{"_type": "tag", "name": "ensure", "path": "src/host.rs", "line": 12, "kind": "method", "scope": "Host"}
{"_type": "tag", "name": "x", "path": "src/host.rs", "line": 13, "kind": "local"}
{"_type": "tag", "name": "main", "path": "src/main.rs", "line": 1, "kind": "function"}
not json"#;

/// Top-level symbols and methods count; fields, locals, bad lines do not.
#[test]
fn symbols_keep_what_an_agent_navigates_by() {
    let files = symbols(TAGS);

    assert_eq!(files["src/host.rs"], ["Host", "run", "ensure"]);
    assert_eq!(files["src/main.rs"], ["main"]);
}

/// Files with more symbols first; the budget cuts whole lines and says how many it left out.
#[test]
fn the_map_ranks_files_and_keeps_the_budget() {
    let files = symbols(TAGS);

    assert_eq!(
        render(&files, BUDGET),
        "src/host.rs: Host run ensure\nsrc/main.rs: main\n"
    );
    assert_eq!(
        render(&files, 30),
        "src/host.rs: Host run ensure\n… 1 more files (raise `budget`, or grep)\n"
    );
}
