use super::*;
use crate::infra::fixture::sh;

#[test]
fn added_lines_come_from_the_new_side_of_each_hunk() {
    let diff = "diff --git a/x.rs b/x.rs\n--- a/x.rs\n+++ b/x.rs\n@@ -3,2 +3,3 @@\n-a\n+a\n@@ -10 +11 @@\n-b\n+b\n@@ -20 +21,0 @@\n-gone\ndiff --git a/old.rs b/old.rs\n--- a/old.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-x\n";

    let files = added_lines(diff);

    assert_eq!(files, [("x.rs".to_string(), BTreeSet::from([3, 4, 5, 11]))]);
}

#[test]
fn a_turn_gets_its_blank_lines_in_mode_fix_and_a_note_in_mode_note() {
    let dir = std::env::temp_dir().join(format!("codehead-density-turn-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t && echo x > a.txt && git add -A && git commit -qm init",
    );
    let start = crate::engine::edits::tree(&dir).unwrap();
    let dense = "function f(a) {\n  const b = a + 1;\n  if (b) {\n    go(b);\n  }\n  return b;\n}\n";

    std::fs::write(dir.join("f.ts"), dense).unwrap();
    let end = crate::engine::edits::tree(&dir).unwrap();

    let note = after_turn(&dir, &start, &end, Mode::Note).unwrap();

    assert!(note.contains("f.ts:3: blank line before the block"), "{note}");
    assert_eq!(std::fs::read_to_string(dir.join("f.ts")).unwrap(), dense);

    let fixed = after_turn(&dir, &start, &end, Mode::Fix).unwrap();

    assert!(
        fixed.contains("2 blank lines inserted in your added code: f.ts:3, 7."),
        "{fixed}"
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("f.ts")).unwrap(),
        "function f(a) {\n  const b = a + 1;\n\n  if (b) {\n    go(b);\n  }\n\n  return b;\n}\n"
    );
    assert_eq!(after_turn(&dir, &start, &end, Mode::Off), None);

    let _ = std::fs::remove_dir_all(dir);
}
