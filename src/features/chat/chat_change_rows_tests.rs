use super::*;
use serde_json::json;

fn call(name: &str, input: serde_json::Value) -> Call {
    Call {
        id: "c1".into(),
        name: name.into(),
        input,
        output: None,
        facts: crate::features::chat::kinds::Facts::default(),
    }
}

fn dump(rows: &[Row]) -> String {
    rows.iter()
        .map(|row| {
            row.line
                .spans
                .iter()
                .map(|span| span.content.as_ref())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// An edit: a file box as the changes view's, kept lines as context, signs on the changed ones.
#[test]
fn an_edit_is_a_file_box_with_context_and_signs() {
    let edit = call(
        "Edit",
        json!({"file_path": "/repo/src/app.rs", "old_string": "fn a() {\n    1\n}", "new_string": "fn a() {\n    2\n}"}),
    );

    let rows = change_rows(&edit, 60, &[]).unwrap();
    let text = dump(&rows);
    let lines: Vec<&str> = text.lines().collect();

    assert!(
        lines[0].starts_with(" /repo/src/app.rs ") && lines[0].ends_with("+1 −1 "),
        "{text}"
    );
    assert!(lines[1].starts_with("     fn a() {"), "{text}");
    assert!(lines[2].starts_with("   -     1"), "{text}");
    assert!(lines[3].starts_with("   +     2"), "{text}");
    assert_eq!(lines.len(), 5, "0 border rows: {text}");
    assert!(
        rows.iter()
            .all(|row| row.line.spans.iter().all(|span| span.style.bg.is_some())),
        "a solid box: {text}"
    );
    assert!(rows.iter().all(|row| row.line.width() == 60), "{text}");
}

/// A long written file: its 1st lines, the rest as a count; a multi edit: a `⋯` row between
/// its edits.
#[test]
fn long_writes_are_cut_and_edits_are_split() {
    let content = (0..100).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n");
    let write = call("Write", json!({"file_path": "notes.md", "content": content}));

    let text = dump(&change_rows(&write, 50, &[]).unwrap());

    assert!(
        text.contains("write · +100 −0") && text.contains("… 60 more lines"),
        "{text}"
    );
    assert!(text.contains("+ line 39") && !text.contains("line 40"), "{text}");

    let multi = call(
        "MultiEdit",
        json!({"file_path": "a.rs", "edits": [
            {"old_string": "x", "new_string": "y"},
            {"old_string": "p", "new_string": "q"},
        ]}),
    );

    let text = dump(&change_rows(&multi, 50, &[]).unwrap());

    assert!(text.contains("+2 −2") && text.contains("  ⋯"), "{text}");
}
