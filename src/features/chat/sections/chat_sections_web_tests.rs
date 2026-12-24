use super::*;
use crate::features::chat::tests::sections::Scene;
use serde_json::json;

#[test]
fn research_shows_what_it_searched_and_the_pages_it_opened() {
    let mut scene = Scene::new();
    let found =
        r#"Links: [{"title":"Docs","url":"https://orca.dev/docs/rows"},{"title":"Blog","url":"https://herdr.io"}]"#;

    scene.tool("WebSearch", json!({"query": "Orca"}), found);
    scene.tool("WebSearch", json!({"query": "herdr"}), found);
    scene.tool("WebFetch", json!({"url": "https://orca.dev/docs/rows"}), "text");

    assert_eq!(scene.rows(), ["▸ searched  the web: Orca, herdr  1 page read  6s"]);

    scene.toggle(0);

    assert!(scene.text().contains("orca.dev/…/rows"), "{}", scene.text());
}

#[test]
fn a_url_is_its_host_and_page() {
    assert_eq!(place("https://orca.dev/docs/a/rows?x=1#y"), "orca.dev/…/rows");
    assert_eq!(place("https://herdr.io/"), "herdr.io");
}

#[test]
fn a_cut_search_says_no_count_it_cannot_read() {
    let mut scene = Scene::new();
    let found = format!(
        "Links: [{}]",
        r#"{"title":"Docs","url":"https://orca.dev/docs/rows"},"#.repeat(200)
    );

    scene.tool(
        "WebSearch",
        json!({"query": "Orca"}),
        &crate::engine::store::cap_output(found),
    );

    assert_eq!(scene.rows(), ["▸ searched  the web: Orca  2s"]);
}

#[test]
fn an_opened_page_never_counts_as_not_opened() {
    let mut scene = Scene::new();

    let found = |other: &str| {
        format!(
            r#"Links: [{{"title":"Docs","url":"https://orca.dev/docs/rows"}},{{"title":"Blog","url":"https://herdr.io"}},{{"title":"Own","url":"{other}"}}]"#
        )
    };

    scene.tool("WebSearch", json!({"query": "Orca"}), &found("https://a.dev"));
    scene.tool("WebSearch", json!({"query": "herdr"}), &found("https://b.dev"));
    scene.tool("WebFetch", json!({"url": "https://orca.dev/docs/rows"}), "text");
    scene.toggle(0);

    let text = scene.text();

    assert!(
        text.contains("3 more results it did not open"),
        "herdr.io, a.dev, b.dev: {text}"
    );
    assert_eq!(text.matches("orca.dev/…/rows").count(), 1, "{text}");
}
