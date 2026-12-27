use std::path::{Path, PathBuf};

use serde_json::json;

use super::{Effects, Site, patch_name, patches};
use crate::engine::store::effect::{Effect, What};
use crate::engine::store::{Kind, outputs};
use crate::infra::{fixture, git::run};

struct Bench {
    id: String,
    dirs: Vec<PathBuf>,
    effects: Effects,
}

impl Bench {
    /// A repo with `a.rs` (3 lines) and `notes.md`, a turn started.
    fn new(name: &str) -> Bench {
        let id = format!("effects-{name}");
        let dir = fixture::temp_dir(&id);

        fixture::sh(&dir, "git init -q -b main && printf 'one\\ntwo\\nthree\\n' > a.rs");
        fixture::sh(
            &dir,
            "printf '# Title\\n\\nold\\n' > notes.md && git add -A && git commit -qm first",
        );

        let mut bench = Bench {
            id,
            dirs: vec![dir.clone()],
            effects: Effects::default(),
        };

        bench.event(&Kind::TurnStart);

        bench
    }

    fn dir(&self) -> &Path {
        &self.dirs[0]
    }

    fn write(&self, path: &str, text: &str) {
        std::fs::write(self.dir().join(path), text).unwrap();
    }

    fn git(&self, args: &str) {
        fixture::sh(self.dir(), &format!("git {args}"));
    }

    fn event(&mut self, kind: &Kind) -> Option<Effect> {
        let site = Site {
            id: &self.id,
            dirs: &self.dirs,
            busy: &["GIGAS".into(), "DNA".into()],
        };

        self.effects.event(&site, "GIGAS", kind).pop()
    }

    /// A shell call that does ACTION meanwhile.
    fn call(&mut self, id: &str, command: &str, action: impl Fn(&Bench)) -> Option<Effect> {
        // a slow machine: after 3 slow comparisons the next call would get none
        self.effects.slow = 0;

        self.event(&Kind::Tool {
            id: id.into(),
            name: "Bash".into(),
            input: json!({"command": command}),
        });

        action(self);

        self.event(&Kind::ToolResult {
            id: id.into(),
            ok: true,
            output: String::new(),
        })
    }

    fn text(&mut self) {
        self.event(&Kind::Text {
            text: "a message".into(),
        });
    }
}

#[test]
fn a_shell_edit_gives_its_files_and_the_row_its_net_patch() {
    let mut bench = Bench::new("shell");

    let first = bench
        .call("1", "sed -i s/two/2/ a.rs", |bench| {
            bench.write("a.rs", "one\n2\nthree\n");
        })
        .unwrap();

    let second = bench
        .call("2", "sed -i s/one/1/ a.rs", |bench| {
            bench.write("a.rs", "1\n2\nthree\n");
        })
        .unwrap();

    assert_eq!(first.row, second.row);
    assert_eq!((second.files[0].add, second.files[0].del), (2, 2));
    assert_eq!(second.others, ["DNA"]);

    let patch = std::fs::read_to_string(outputs::path(&bench.id, &patch_name(&second.row))).unwrap();

    assert!(patch.contains("-one\n-two\n+1\n+2\n three"), "{patch}");
}

#[test]
fn a_message_ends_the_row_and_a_formatter_has_its_own() {
    let mut bench = Bench::new("rows");
    let edit = |text: &'static str| move |bench: &Bench| bench.write("a.rs", text);

    let first = bench.call("1", "python3 x.py", edit("1\n")).unwrap();
    let formatter = bench.call("2", "cargo fmt", edit("2\n")).unwrap();
    let same = bench.call("3", "python3 x.py", edit("3\n")).unwrap();

    bench.text();
    let next = bench.call("4", "python3 x.py", edit("4\n")).unwrap();

    assert_ne!(first.row, formatter.row);
    assert_eq!(first.row, same.row);
    assert_ne!(same.row, next.row);
    assert_eq!((next.files[0].add, next.files[0].del), (1, 1), "only its own change");
}

#[test]
fn a_call_that_changes_nothing_and_edits_of_the_owner_between_turns_give_no_effect() {
    let mut bench = Bench::new("owner");

    assert_eq!(bench.call("1", "ls", |_| ()), None);

    bench.event(&serde_json::from_value(json!({
        "kind": "turn_end", "cost": 0.0, "input": 0, "output": 0, "cache_read": 0, "cache_write": 0, "ctx": 0, "ms": 1,
    })).unwrap());
    bench.write("a.rs", "the owner\n");
    bench.event(&Kind::TurnStart);

    assert_eq!(bench.call("2", "ls", |_| ()), None);
}

#[test]
fn new_deleted_renamed_executable_and_put_back_files_are_named() {
    use std::os::unix::fs::PermissionsExt as _;

    let mut bench = Bench::new("kinds");

    let effect = bench
        .call("1", "x", |bench| {
            let path = |name: &str| bench.dir().join(name);

            bench.write("new.rs", "fn main() {}\n");
            std::fs::rename(path("a.rs"), path("b.rs")).unwrap();
            std::fs::set_permissions(path("notes.md"), std::fs::Permissions::from_mode(0o755)).unwrap();
        })
        .unwrap();

    let file = |effect: &Effect, path: &str| effect.files.iter().find(|file| file.path == path).cloned().unwrap();

    assert_eq!(file(&effect, "new.rs").what, What::New);
    assert_eq!(file(&effect, "b.rs").note, "was a.rs");
    assert_eq!(file(&effect, "notes.md").note, "now executable");

    let effect = bench
        .call("2", "x", |bench| {
            std::fs::remove_file(bench.dir().join("new.rs")).unwrap();
        })
        .unwrap();

    assert_eq!(file(&effect, "new.rs").what, What::Back);
}

#[test]
fn line_ends_are_told_and_a_page_keeps_its_whole_text() {
    let mut bench = Bench::new("lines");

    let effect = bench
        .call("1", "unix2dos a.rs", |bench| {
            bench.write("a.rs", "one\r\ntwo\r\nthree\r\n");
            bench.write("notes.md", "# Title\n\nnew\n");
        })
        .unwrap();

    assert_eq!(effect.files[0].note, "only line ends");

    let patch = std::fs::read_to_string(outputs::path(&bench.id, &patch_name(&effect.row))).unwrap();

    assert!(patch.contains(" # Title\n \n-old\n+new"), "{patch}");
}

#[test]
fn a_commit_is_told_and_files_git_brings_are_not_the_agents() {
    let mut bench = Bench::new("git");

    bench.call("1", "sed", |bench| bench.write("a.rs", "1\n"));

    let commit = bench
        .call("2", "git add -A && git commit -qm 'fix: it'", |bench| {
            bench.git("add -A");
            bench.git("commit -qm it");
        })
        .unwrap();

    let head = commit.head.unwrap();

    assert!(commit.files.is_empty() && head.commit);
    assert_eq!((head.subject.as_str(), head.branch.as_str()), ("it", "main"));
    assert_eq!((head.commits, head.files, head.add, head.del), (1, 1, 1, 3));

    bench.text();

    let back = bench
        .call("3", "git checkout HEAD~1 -- a.rs", |bench| {
            bench.git("checkout HEAD~1 -- a.rs");
        })
        .unwrap();

    assert!(back.files.is_empty() && !back.head.as_ref().unwrap().commit);
    assert_eq!(back.head.unwrap().files, 1);
}

#[test]
fn a_git_command_that_undoes_the_rows_own_edit_leaves_it_as_put_back() {
    let mut bench = Bench::new("undo");

    bench.call("1", "sed", |bench| bench.write("a.rs", "1\n"));
    let effect = bench
        .call("2", "git checkout a.rs", |bench| bench.git("checkout a.rs"))
        .unwrap();

    assert_eq!(effect.files[0].what, What::Back);
}

#[test]
fn nothing_goes_into_the_repo() {
    let mut bench = Bench::new("clean");
    let objects = |bench: &Bench| run(bench.dir(), &["count-objects"], None, None).unwrap();
    let before = objects(&bench);

    bench.call("1", "x", |bench| bench.write("new.rs", "text that is new\n"));

    assert_eq!(objects(&bench), before);
}

#[test]
fn a_patch_over_the_limit_keeps_the_header_of_its_largest_file() {
    let small = "diff --git a/s b/s\n--- a/s\n+++ b/s\n@@ -1 +1 @@\n-a\n+b\n";
    let large = format!(
        "diff --git a/l b/l\n--- a/l\n+++ b/l\n@@ -0,0 +1 @@\n{}",
        "+line\n".repeat(60_000)
    );

    let capped = patches::cap(&format!("{large}{small}"));

    assert_eq!(capped, format!("diff --git a/l b/l\n--- a/l\n+++ b/l\n{small}"));
}

#[test]
fn the_first_commit_of_a_repo_is_told_with_its_files() {
    let mut bench = Bench::new("first-commit");

    fixture::sh(bench.dir(), "rm -rf .git && git init -q -b main");
    bench.call("0", "ls", |_| {});

    let commit = bench
        .call("1", "git add -A && git commit -qm first", |bench| {
            bench.git("add -A");
            bench.git("commit -qm first");
        })
        .unwrap();

    let head = commit.head.unwrap();

    assert_eq!((head.commits, head.files, head.add, head.del), (1, 2, 6, 0));
}
