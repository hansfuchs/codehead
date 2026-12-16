use super::*;

#[test]
fn first_hunk_skips_deleted_files() {
    let diff = "diff --git a/gone.rs b/gone.rs\n--- a/gone.rs\n+++ /dev/null\n@@ -1,3 +0,0 @@\n-x\n\
                diff --git a/src/main.rs b/src/main.rs\n--- a/src/main.rs\n+++ b/src/main.rs\n@@ -10,0 +11,2 @@\n+y\n";

    let at = first_hunk(diff);

    assert_eq!(at, Some((PathBuf::from("src/main.rs"), 11)));
}

#[test]
fn first_hunk_of_0_change_is_none() {
    assert_eq!(first_hunk(""), None);
}
