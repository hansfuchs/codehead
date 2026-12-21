use crate::features::chat::tests::sections::{Scene, ran};
use serde_json::json;

const NESTED: &str = "error: this block is too nested
  --> src/rows.rs:12:5
   |
12 |     if x {
   |
error: this block is too nested
  --> src/memo.rs:40:9
   |
40 |         if y {
   |
error: could not compile `codehead` due to 2 previous errors";

#[test]
fn a_red_check_names_its_cause_and_opens_to_its_places() {
    let mut scene = Scene::new();

    scene.red("cargo clippy", NESTED);

    assert_eq!(
        scene.rows(),
        ["▸ checked  clippy  this block is too nested  2 errors  ✗  2s"]
    );

    scene.toggle(0);
    let text = scene.text();

    assert!(text.contains("2 places, 2 files"), "{text}");
    assert!(text.contains("rows.rs:12") && text.contains("memo.rs:40"), "{text}");
}

#[test]
fn a_check_that_turns_green_is_1_row_with_what_was_wrong() {
    let mut scene = Scene::new();

    scene.red("cargo clippy", NESTED);
    scene.edit("src/rows.rs", "    if x {", "    when(x);");
    scene.saw("cargo clippy", "    Finished `dev` profile", ran("cargo clippy", 0));

    let rows = scene.rows();

    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows.iter()
            .any(|row| row == "▸ checked  clippy  clean, after 2 errors  ✓  4s"),
        "{rows:?}"
    );

    let nth = rows.iter().position(|row| row.contains("checked")).unwrap();

    scene.toggle(nth);
    let text = scene.text();

    assert!(text.contains("this block is too nested"), "{text}");
    assert!(text.contains("when(x);"), "the hunk that fixed it: {text}");
}

#[test]
fn a_check_is_green_only_for_the_files_it_saw() {
    let mut scene = Scene::new();

    scene.saw(
        "cargo test",
        "test result: ok. 2058 passed; 0 failed",
        ran("cargo test", 0),
    );

    assert_eq!(scene.rows(), ["▸ checked  tests  2,058 passed  ✓  2s"]);

    scene.edit("src/a.rs", "1", "2");

    let rows = scene.rows();

    assert!(
        rows.iter()
            .any(|row| row == "▸ checked  tests  2,058 passed, before the last edit  ✓  2s"),
        "{rows:?}"
    );
}

/// A pipe hides the exit code: the words of the output are no proof.
#[test]
fn without_an_exit_code_it_quotes_the_output() {
    let mut scene = Scene::new();

    scene.bash("cargo test 2>&1 | tail -5", "test result: ok. 2058 passed; 0 failed");

    assert_eq!(
        scene.rows(),
        ["▸ checked  tests  the output says 2,058 passed  no exit code  2s"]
    );
}

#[test]
fn a_check_that_did_not_end_has_0_verdict() {
    let mut scene = Scene::new();
    let id = scene.start("Bash", json!({"command": "cargo test", "timeout": 120_000}));

    scene.end(&id, false, "Command timed out after 2m 0.0s");

    let rows = scene.rows();

    assert!(
        rows[0].contains("stopped at 120s") && !rows[0].contains('✗'),
        "{rows:?}"
    );
}

#[test]
fn an_unknown_output_shows_the_exit_code_and_the_last_lines() {
    let mut scene = Scene::new();

    scene.red("just check", "one\ntwo\nrecipe failed on line 3");

    assert_eq!(scene.rows(), ["▸ checked  just check  exit 1, 3 lines  ✗  2s"]);

    scene.toggle(0);

    assert!(scene.text().contains("recipe failed on line 3"), "{}", scene.text());
}

#[test]
fn a_place_names_a_file_by_whole_folder_names() {
    assert!(super::same_file("src/a.rs", "a.rs"));
    assert!(super::same_file("a.rs", "/repo/src/a.rs"));
    assert!(!super::same_file("src/data.rs", "a.rs"));
}
