use crate::features::chat::tests::sections::Scene;
use serde_json::json;

#[test]
fn other_commands_are_1_row_and_a_failed_one_is_its_own() {
    let mut scene = Scene::new();

    scene.bash("pnpm install", "done");
    scene.red("pnpm rebuild", "ERR no such package");

    let rows = scene.rows();

    assert_eq!(rows.len(), 2, "{rows:?}");
    assert!(
        rows[1].contains("pnpm rebuild") && rows[1].contains("exit 1"),
        "{rows:?}"
    );
}

#[test]
fn a_denied_command_says_who_denied_it() {
    let mut scene = Scene::new();
    let id = scene.start("Bash", json!({"command": "git checkout -q ."}));

    scene.end(
        &id,
        false,
        "Permission for this action was denied by the Claude Code auto mode classifier. Reason: x",
    );

    let rows = scene.rows();

    assert!(
        rows[0].starts_with("▸ denied  ") && rows[0].contains("by auto mode"),
        "{rows:?}"
    );
}

#[test]
fn bookkeeping_has_0_rows() {
    let mut scene = Scene::new();

    scene.tool("ToolSearch", json!({"query": "select:x"}), "ok");
    scene.tool("mcp__codehead__thread", json!({"op": "title"}), "ok");

    assert_eq!(scene.text().trim(), "");
}
