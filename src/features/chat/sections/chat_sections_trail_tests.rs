use crate::features::chat::tests::sections::Scene;
use serde_json::json;

#[test]
fn looking_around_is_1_row_with_its_steps_inside() {
    let mut scene = Scene::new();

    scene.tool("Grep", json!({"pattern": "open_runs"}), "src/a.rs:1\nsrc/b.rs:4");

    for name in ["a", "b", "c"] {
        scene.tool("Read", json!({"file_path": format!("src/{name}.rs")}), "1\tone\n2\ttwo");
    }

    assert_eq!(scene.rows(), ["▸ looked  for open_runs, then through 3 files  8s"]);

    scene.toggle(0);
    let text = scene.text();

    assert!(
        text.contains("open_runs") && text.contains("a.rs") && text.contains("c.rs"),
        "{text}"
    );
}

#[test]
fn a_failed_look_stays_in_its_trail() {
    let mut scene = Scene::new();

    scene.bash("cat src/a.rs", "fn a() {}");
    scene.red("cat src/gone.rs", "cat: src/gone.rs: No such file or directory");

    let rows = scene.rows();

    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(!rows[0].contains('✗'), "{rows:?}");

    scene.toggle(0);

    assert!(scene.text().contains("gone.rs"), "{}", scene.text());
}

#[test]
fn a_long_trail_is_cut() {
    let mut scene = Scene::new();

    for i in 0..30 {
        scene.tool("Read", json!({"file_path": format!("src/file{i}.rs")}), "1\tone");
        scene.tool("Grep", json!({"pattern": format!("word{i}")}), "");
    }

    scene.toggle(0);

    assert!(scene.text().lines().count() < 30, "{}", scene.text());
}

#[test]
fn a_failed_look_says_why() {
    let mut scene = Scene::new();

    scene.tool("Grep", json!({"pattern": "one"}), "Found 2 files\nsrc/a.rs\nsrc/b.rs");
    let id = scene.start("Read", json!({"file_path": "src/big.rs"}));

    scene.end(&id, false, "EACCES: permission denied, open 'src/big.rs'");
    let id = scene.start("Read", json!({"file_path": "src/gone.rs"}));

    scene.end(&id, false, "File does not exist.");
    scene.toggle(0);

    let text = scene.text();

    let row = |name: &str| {
        text.lines()
            .find(|row| row.contains(name))
            .unwrap_or_default()
            .to_string()
    };

    assert!(text.contains("2 hits"), "0 hit for the header: {text}");
    assert!(row("big.rs").contains("permission denied"), "{text}");
    assert!(row("gone.rs").contains("not found"), "{text}");
}
