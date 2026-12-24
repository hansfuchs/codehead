use crate::engine::store::effect::{Effect, What};
use crate::features::chat::tests::sections::{Scene, by_kind, touched};
use serde_json::json;

#[test]
fn a_shell_edit_shows_files_and_lines_like_an_edit_tool() {
    let mut scene = Scene::new();

    scene.changes(
        "sed -i s/a/b/ src/*.rs",
        &[
            touched("src/rows.rs", 3, 1),
            touched("src/chat/mod.rs", 20, 4),
            touched("src/memo.rs", 1, 1),
            by_kind("src/old.rs", What::Deleted, ""),
        ],
    );

    assert_eq!(
        scene.rows(),
        ["▸ edited  chat/mod.rs, rows.rs and 1 more, 1 deleted  +24 −6  2s"]
    );
}

#[test]
fn what_nobody_edited_by_hand_says_what_happened() {
    let row = |files: &[crate::engine::store::effect::Touched], command: &str| {
        let mut scene = Scene::new();

        scene.changes(command, files);
        scene.rows().remove(0)
    };

    assert_eq!(
        row(&[by_kind("src/stage.rs", What::Back, "")], "python3 fix.py"),
        "▸ edited  stage.rs  changed and put back  2s"
    );
    assert_eq!(
        row(
            &[by_kind("release.sh", What::Edited, "now executable")],
            "chmod +x release.sh"
        ),
        "▸ edited  release.sh  now executable  2s"
    );
    assert_eq!(
        row(&[touched("src/a.rs", 4, 4), touched("src/b.rs", 1, 1)], "cargo fmt"),
        "▸ formatted  2 files  by cargo fmt  2s"
    );
    assert_eq!(
        row(
            &[
                by_kind("b.rs", What::Renamed, "was a.rs"),
                by_kind("old.rs", What::Deleted, "")
            ],
            "git mv a.rs b.rs; rm old.rs"
        ),
        "▸ deleted  old.rs  also 1 renamed  2s"
    );
}

#[test]
fn a_failed_edit_says_what_its_tool_said() {
    let mut scene = Scene::new();
    let id = scene.start(
        "Edit",
        json!({"file_path": "src/a.rs", "old_string": "x", "new_string": "y"}),
    );

    scene.end(
        &id,
        false,
        "<tool_use_error>String to replace not found in file.</tool_use_error>",
    );

    let rows = scene.rows();

    assert!(
        rows[0].contains("a.rs  String to replace not found in file.") && rows[0].contains("failed"),
        "{rows:?}"
    );
}

#[test]
fn an_open_edit_shows_its_hunks_and_what_was_read_before() {
    let mut scene = Scene::new();

    scene.tool("Read", json!({"file_path": "src/a.rs"}), "1\tfn a() {}");
    scene.tool("Grep", json!({"pattern": "fn a"}), "src/a.rs:1");
    scene.edit("src/a.rs", "fn a() {\n    1\n}", "fn a() {\n    2\n}");

    let rows = scene.rows();

    assert_eq!(rows.len(), 1, "reading for an edit has 0 row of its own: {rows:?}");

    scene.toggle(0);
    let text = scene.text();

    assert!(
        text.contains("src/a.rs") && text.contains('1') && text.contains('2'),
        "{text}"
    );
    assert!(text.contains("▸ read before: "), "{text}");
    assert!(!text.contains("for fn a"), "{text}");

    scene.part(0, super::READ);

    assert!(scene.text().contains("▾ read before: "), "{}", scene.text());
}

#[test]
fn an_old_thread_without_hunks_says_so() {
    let mut scene = Scene::new();

    scene.changes("sed -i s/a/b/ src/a.rs", &[touched("src/a.rs", 2, 2)]);
    scene.toggle(0);

    assert!(scene.text().contains("the hunks were not recorded"), "{}", scene.text());
}

#[test]
fn other_agents_and_a_long_list_of_files_are_in_the_open_part() {
    let mut scene = Scene::new();
    let mut files: Vec<_> = (0..20)
        .map(|i| by_kind(&format!("old/{i}.rs"), What::Deleted, ""))
        .collect();

    files.push(touched("src/a.rs", 1, 0));
    scene.saw(
        "python3 tidy.py",
        "",
        Effect {
            files,
            others: vec!["bob".into()],
            ..Effect::default()
        },
    );
    scene.toggle(0);

    let closed = scene.text();

    assert!(closed.contains("bob was working in the folder too"), "{closed}");
    assert!(
        closed.contains("old/9.rs") && !closed.contains("old/10.rs") && closed.contains("▸ 10 more files"),
        "{closed}"
    );

    scene.part(0, super::OTHERS);
    let open = scene.text();

    assert!(open.contains("old/19.rs") && open.contains("show less"), "{open}");
}

#[test]
fn a_symbol_is_its_name_not_a_keyword() {
    assert_eq!(super::name_of("pub const fn foo() {").as_deref(), Some("foo"));
    assert_eq!(super::name_of("let mut x = 1;").as_deref(), Some("x"));
    assert_eq!(super::name_of("enum class Color {").as_deref(), Some("Color"));
}
