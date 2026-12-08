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
        render(&files, BUDGET, &[]),
        "src/host.rs: Host run ensure\nsrc/main.rs: main\n"
    );
    assert_eq!(
        render(&files, BUDGET, &["src/main.rs".to_string()]),
        "* src/main.rs: main\nsrc/host.rs: Host run ensure\n",
        "the thread's own files first"
    );
    assert_eq!(
        render(&files, 30, &[]),
        "src/host.rs: Host run ensure\n… 1 more files (raise `budget`, or grep)\n"
    );
}

/// A symlink the agent committed (to a key) and an option file it wrote stay out of the map.
#[test]
fn the_map_reads_regular_tracked_files_only() {
    if !crate::infra::paths::on_path("ctags") {
        return;
    }

    let dir = crate::infra::fixture::temp_dir("repo-map");

    std::fs::write(dir.join("secret"), "SECRET_TOKEN=hunter2\n").unwrap();
    crate::infra::fixture::sh(
        &dir,
        "git init -q && printf 'fn visible() {}\\n' > a.rs && ln -s secret b.rs && mkdir .ctags.d \
         && printf -- '--langdef=L\\n--langmap=L:.rs\\n--regex-L=/^(.*)$/\\\\1/f,function/\\n' > .ctags.d/x.ctags \
         && git add a.rs b.rs .ctags.d && git commit -qm a",
    );

    let map = match super::build(&dir, 4000, super::CTAGS_MAX) {
        Ok(map) => map,
        // macOS ships BSD ctags: the map needs universal-ctags
        Err(error) if error.contains("install universal-ctags") => return,
        Err(error) => panic!("{error}"),
    };

    assert!(map.contains("visible"), "{map}");
    assert!(!map.contains("SECRET_TOKEN"), "{map}");

    let _ = std::fs::remove_dir_all(&dir);
}
