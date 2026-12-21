use super::*;
use serde_json::json;

fn done(name: &str, input: &serde_json::Value) -> Call {
    let mut call = Call::new("c1", name, input, 0);

    call.finish(true, "ok", 1);
    call
}

#[test]
fn an_edit_keeps_same_lines_as_context() {
    let input =
        json!({"file_path": "src/a.rs", "old_string": "fn a() {\n    1\n}", "new_string": "fn a() {\n    2\n}"});
    let files = files(&[done("Edit", &input)]);

    assert_eq!((files[0].path.as_str(), files[0].add, files[0].del), ("src/a.rs", 1, 1));
}

#[test]
fn a_written_file_and_several_edits_add_up() {
    let write = done("Write", &json!({"file_path": "notes.md", "content": "one\ntwo\nthree"}));
    let edits = json!({"file_path": "a.rs", "edits": [
        {"old_string": "x", "new_string": "y"},
        {"old_string": "p", "new_string": "q"},
    ]});
    let files = files(&[write, done("MultiEdit", &edits)]);
    let sizes: Vec<(usize, usize)> = files.iter().map(|file| (file.add, file.del)).collect();

    assert_eq!(sizes, [(3, 0), (2, 2)]);
}

#[test]
fn a_failed_edit_changed_nothing() {
    let mut call = Call::new(
        "c1",
        "Edit",
        &json!({"file_path": "a.rs", "old_string": "x", "new_string": "y"}),
        0,
    );

    call.finish(false, "String to replace not found", 1);

    assert_eq!(files(&[call]).len(), 0);
}
