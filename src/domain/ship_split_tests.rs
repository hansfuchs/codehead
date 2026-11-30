use super::*;
use crate::infra::fixture::sh;

fn claim(id: &str, files: &[(&str, bool, u64)]) -> Claim {
    Claim {
        id: id.to_string(),
        files: files
            .iter()
            .map(|(path, tool, at)| (path.to_string(), Mark { tool: *tool, at: *at }))
            .collect(),
    }
}

fn group(id: &str, files: &[&str]) -> Group {
    Group {
        id: id.to_string(),
        files: files.iter().copied().map(String::from).collect(),
    }
}

fn dirty(files: &[&str]) -> Vec<String> {
    files.iter().copied().map(String::from).collect()
}

/// 3 threads on 1 checkout: each file to its last writer, the owner's file to the shipper,
/// the shipper's group last.
#[test]
fn each_file_goes_to_the_thread_that_wrote_it_last() {
    let claims = [
        claim("ship", &[("a.rs", false, 10)]),
        claim("ui", &[("b.rs", false, 20), ("c.rs", false, 50)]),
        claim("cli", &[("c.rs", true, 30), ("d.rs", false, 40)]),
        claim("idle", &[("old.rs", false, 5)]),
    ];

    let groups = split(&dirty(&["a.rs", "b.rs", "c.rs", "d.rs", "owner.rs"]), "ship", &claims);

    assert_eq!(
        groups,
        [
            group("ui", &["b.rs"]),
            group("cli", &["c.rs", "d.rs"]),
            group("ship", &["a.rs", "owner.rs"])
        ],
        "a tool call outranks a later turn's tree; 0 empty group of another thread"
    );
}

/// The same evidence for 2 threads: the shipper's. 0 file of its own: an empty last group.
#[test]
fn a_tie_goes_to_the_shipper_and_its_group_stays_when_empty() {
    let claims = [
        claim("ship", &[("a.rs", false, 10)]),
        claim("ui", &[("a.rs", false, 10)]),
    ];

    let tie = split(&dirty(&["a.rs"]), "ship", &claims);
    let none_own = split(&dirty(&["b.rs"]), "ui", &[claim("ship", &[("b.rs", true, 1)])]);

    assert_eq!(tie, [group("ship", &["a.rs"])]);
    assert_eq!(none_own, [group("ship", &["b.rs"]), group("ui", &[])]);
}

/// Staging a group: only its files in the index (a new file, a deleted one, a glob-like name),
/// every other change out of it.
#[test]
fn stage_puts_only_the_group_files_in_the_index() {
    let dir = crate::infra::fixture::temp_dir("ship-split-stage");

    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t \
         && echo a > a.rs && echo b > b.rs && git add -A && git commit -qm init \
         && echo a2 > a.rs && rm b.rs && echo n > '*new.rs' && echo o > other.rs && git add other.rs",
    );

    stage(&dir, &dirty(&["a.rs", "b.rs", "*new.rs"])).unwrap();
    let staged = crate::domain::changes::git(&dir, &["diff", "--cached", "--name-only"]).unwrap();

    assert_eq!(staged.lines().collect::<Vec<_>>(), ["*new.rs", "a.rs", "b.rs"]);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A file tool call names an absolute path: the file from the top dir; outside it, 0 file.
#[test]
fn a_file_tool_call_names_its_file_from_the_top_dir() {
    let dir = crate::infra::fixture::temp_dir("ship-split-tool");

    std::fs::create_dir_all(dir.join("src")).unwrap();
    let top = std::fs::canonicalize(&dir).unwrap();
    let input = |path: &Path| serde_json::json!({ "file_path": path.display().to_string() });

    let inside = tool_file(&top, "Write", &input(&dir.join("src/new.rs")));
    let outside = tool_file(&top, "Edit", &input(Path::new("/etc/hosts")));
    let read = tool_file(&top, "Read", &input(&dir.join("src/new.rs")));

    assert_eq!(inside.as_deref(), Some("src/new.rs"));
    assert_eq!(outside, None);
    assert_eq!(read, None, "a read writes 0 file");

    let _ = std::fs::remove_dir_all(&dir);
}
