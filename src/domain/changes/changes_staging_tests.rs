use super::*;
use crate::infra::fixture::sh;

fn repo(name: &str) -> PathBuf {
    let dir = crate::infra::fixture::temp_dir(name);

    sh(
        &dir,
        "git init -q -b main && git config user.email t@t && git config user.name t && git config commit.gpgsign false && \
         git config core.autocrlf false",
    );
    dir
}

/// NAME in DIR: committed with BEFORE, now AFTER.
fn changed(dir: &Path, name: &str, before: &[u8], after: &[u8]) {
    std::fs::write(dir.join(name), before).unwrap();
    sh(dir, "git add -A && git commit -qm before");
    std::fs::write(dir.join(name), after).unwrap();
}

/// What the index holds of NAME.
fn staged(dir: &Path, name: &str) -> String {
    git(dir, &["show", &format!(":{name}")]).unwrap()
}

fn all() -> patch::Pick {
    patch::Pick {
        all: true,
        ..Default::default()
    }
}

fn line(number: u32, old: &str) -> patch::Pick {
    patch::Pick {
        adds: [number].into(),
        dels: [(number, old.to_string())].into(),
        all: false,
    }
}

#[test]
fn a_crlf_file_stages_by_hunk_and_by_line() {
    let dir = repo("staging-crlf");

    changed(&dir, "x", b"a\r\nb\r\nc\r\n", b"a\r\nB\r\nc\r\n");
    run_op(&dir, &Op::StageHunk("x".into(), 2)).unwrap();

    assert_eq!(staged(&dir, "x"), "a\r\nB\r\nc\r\n");

    run_op(&dir, &Op::UnstageHunk("x".into(), 2)).unwrap();

    assert_eq!(staged(&dir, "x"), "a\r\nb\r\nc\r\n");

    run_op(&dir, &Op::StageLines(vec![("x".into(), line(2, "b"))])).unwrap();

    assert_eq!(staged(&dir, "x"), "a\r\nB\r\nc\r\n");

    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn odd_file_names_stage_whole_and_by_line() {
    let dir = repo("staging-names");

    for name in [
        "a b.txt",
        "\u{fc}.txt",
        "a[1].txt",
        "tab\there",
        "say \"hi\"",
        "back\\slash",
    ] {
        changed(&dir, name, b"old\n", b"new\n");
        run_op(&dir, &Op::Stage(name.into())).unwrap_or_else(|error| panic!("{name}: {error}"));

        assert_eq!(staged(&dir, name), "new\n", "{name}");

        run_op(&dir, &Op::Unstage(name.into())).unwrap_or_else(|error| panic!("{name}: {error}"));

        assert_eq!(staged(&dir, name), "old\n", "{name}");

        let picked = Op::StageLines(vec![(name.into(), line(1, "old"))]);

        run_op(&dir, &picked).unwrap_or_else(|error| panic!("{name}: {error}"));

        assert_eq!(staged(&dir, name), "new\n", "{name}");
        assert!(load(&dir).unwrap().files.iter().any(|file| file.path == name), "{name}");
    }

    let _ = std::fs::remove_dir_all(dir);
}

/// `a[1].txt` is that file, never the pattern that means `a1.txt`.
#[test]
fn a_pattern_in_a_name_stages_that_file_only() {
    let dir = repo("staging-pattern");

    std::fs::write(dir.join("a[1].txt"), "x\n").unwrap();
    std::fs::write(dir.join("a1.txt"), "x\n").unwrap();
    run_op(&dir, &Op::Stage("a[1].txt".into())).unwrap();

    assert_eq!(git(&dir, &["ls-files"]).unwrap(), "a[1].txt\n");

    let _ = std::fs::remove_dir_all(dir);
}

/// The owner's git config changes how a diff looks, never what codehead reads.
#[test]
fn diff_settings_of_the_owner_change_nothing() {
    let dir = repo("staging-config");

    changed(&dir, "x", b"old\n", b"new\n");

    for setting in [
        "diff.mnemonicPrefix true",
        "diff.noprefix true",
        "diff.external false",
        "color.ui always",
    ] {
        sh(&dir, &format!("git config {setting}"));

        let changes = load(&dir).unwrap_or_else(|error| panic!("{setting}: {error}"));

        assert_eq!(changes.files.len(), 1, "{setting}");
        assert_eq!(changes.files[0].path, "x", "{setting}");

        run_op(&dir, &Op::StageHunk("x".into(), 1)).unwrap_or_else(|error| panic!("{setting}: {error}"));

        assert_eq!(staged(&dir, "x"), "new\n", "{setting}");

        run_op(&dir, &Op::Unstage("x".into())).unwrap();
    }

    let _ = std::fs::remove_dir_all(dir);
}

/// 1 of 2 lines added after a last line without a newline: git must not join them.
#[test]
fn a_line_after_an_unfinished_last_line_stages() {
    let dir = repo("staging-newline");

    changed(&dir, "x", b"a", b"a\nb\nc");
    let picked = patch::Pick {
        adds: [2].into(),
        ..Default::default()
    };

    run_op(&dir, &Op::StageLines(vec![("x".into(), picked)])).unwrap();

    assert_eq!(staged(&dir, "x"), "a\nb\n");

    let _ = std::fs::remove_dir_all(dir);
}

/// 2 equal lines, the 2nd one staged: a stash of the 1st leaves the index alone.
#[test]
fn equal_lines_are_told_apart_in_the_index() {
    let diff = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,4 +1,6 @@\n a\n+same\n b\n c\n+same\n d\n";
    let cached = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,4 +1,5 @@\n a\n b\n c\n+same\n d\n";
    let pick = |number: u32| patch::Pick {
        adds: [number].into(),
        ..Default::default()
    };

    assert_eq!(index_pick(diff, cached, &pick(2)), None);
    assert_eq!(index_pick(diff, cached, &pick(5)), Some(pick(4)));
}

#[test]
fn a_text_that_is_not_utf8_stays_as_it_is() {
    let dir = repo("staging-latin1");
    let after = b"\xfcber\nnew\n";

    changed(&dir, "x", b"\xfcber\nold\n", after);

    let staged = run_op(&dir, &Op::StageHunk("x".into(), 2));
    let stashed = stash_items(&dir, "stash-latin1-0000", "HEAD", &[("x".into(), String::new(), all())]);

    // -U0: the hunk itself is plain text
    assert_eq!(staged, Ok("staged the hunk at x:2".into()));
    assert!(stashed.unwrap_err().contains("not UTF-8"));
    assert_eq!(std::fs::read(dir.join("x")).unwrap(), after);

    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(crate::engine::store::thread_dir("stash-latin1-0000"));
}

/// The entry is on disk before the lines leave; a stash that cannot be written leaves them in the file.
#[test]
fn a_stash_that_cannot_be_written_moves_no_line() {
    let dir = repo("stash-record");
    let thread = "stash-record-0000";
    let store = crate::engine::store::thread_dir(thread);
    let items = [("x".to_string(), String::new(), all())];

    changed(&dir, "x", b"old\n", b"new\n");
    std::fs::create_dir_all(store.join("stash.json")).unwrap();

    assert!(stash_items(&dir, thread, "HEAD", &items).is_err());
    assert_eq!(std::fs::read_to_string(dir.join("x")).unwrap(), "new\n");

    std::fs::remove_dir(store.join("stash.json")).unwrap();

    assert_eq!(stash_items(&dir, thread, "HEAD", &items), Ok(1));
    assert_eq!(std::fs::read_to_string(dir.join("x")).unwrap(), "old\n");

    git_in(&dir, &["apply", "-"], &stash::read(thread)[0].patch).unwrap();

    assert_eq!(std::fs::read_to_string(dir.join("x")).unwrap(), "new\n");

    let _ = std::fs::remove_dir_all(dir);
    let _ = std::fs::remove_dir_all(store);
}

/// A renamed file is 1 row of the view: both of its paths go in and out of the index.
#[test]
fn a_rename_stages_and_unstages_whole() {
    let dir = repo("staging-rename");

    std::fs::write(dir.join("old.txt"), "1\n2\n3\n4\n5\n").unwrap();
    sh(&dir, "git add -A && git commit -qm before && git mv old.txt new.txt");
    run_op(&dir, &Op::Unstage("new.txt".into())).unwrap();

    assert_eq!(git(&dir, &["ls-files"]).unwrap(), "old.txt\n");

    let _ = std::fs::remove_dir_all(dir);
}
