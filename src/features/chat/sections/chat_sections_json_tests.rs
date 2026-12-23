use serde_json::json;

use super::pretty;
use crate::features::chat::tests::sections::Scene;

#[test]
fn json_gets_a_row_per_field_and_its_texts_real_lines() {
    let text = json!({"op": "step", "text": "done:\n- a \"b\"", "nested": "{\"ok\":true}", "none": []}).to_string();

    assert_eq!(
        pretty(&text).unwrap(),
        "{\n  \"op\": \"step\",\n  \"text\": \"done:\n    - a \"b\"\",\n  \"nested\": {\n    \"ok\": true\n  },\n  \"none\": []\n}"
    );
    assert_eq!(
        pretty("{\"i\":1}\n{\"i\":2}\n").unwrap(),
        "{\n  \"i\": 1\n}\n{\n  \"i\": 2\n}"
    );
}

#[test]
fn other_text_stays_as_it_is() {
    for text in [
        "",
        "ok",
        "12",
        "[1/3] compile",
        "{\"cut\": ",
        "{} and more",
        "[ok] built",
    ] {
        assert_eq!(pretty(text), None, "{text}");
    }
}

#[test]
fn a_tool_shows_its_json_input_and_output_formatted() {
    let mut scene = Scene::new();

    scene.tool(
        "mcp__linear__save",
        json!({"title": "Fix it", "body": "one\ntwo"}),
        "{\"id\":7,\"state\":{\"name\":\"open\"}}",
    );
    scene.toggle(0);
    let text = scene.text();

    assert!(text.contains("\"title\": \"Fix it\","), "{text}");

    // the last lines of the output, each at its own column
    let column = |part: &str| {
        text.lines()
            .find_map(|line| line.find(part))
            .unwrap_or_else(|| panic!("{part} in {text}"))
    };

    assert_eq!(column("\"name\": \"open\""), column("\"title\": \"Fix it\"") + 2);
    assert!(!text.contains("\\n"), "{text}");
}
