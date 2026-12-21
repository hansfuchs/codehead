use crate::features::chat::tests::sections::Scene;
use serde_json::json;

#[test]
fn a_try_out_shows_what_it_tries_and_its_result() {
    let mut scene = Scene::new();

    scene.tool(
        "Bash",
        json!({"command": "python3 - <<'E'\nprint(1)\nprint(2)\nE", "description": "Measure the row heights"}),
        "rows 12\ncols 80\nwide ok",
    );

    let rows = scene.rows();

    assert!(
        rows[0].starts_with("▸ tried  Measure the row heights") && rows[0].contains('3'),
        "{rows:?}"
    );

    scene.toggle(0);
    let text = scene.text();

    assert!(text.contains("cols") && text.contains("80"), "{text}");
    assert!(!text.contains("print(1)"), "the code is behind `what ran`: {text}");

    scene.steps(0);

    assert!(scene.text().contains("print(1)"), "{}", scene.text());
}
