use super::*;
use std::time::Instant;

fn ids(models: &[Model]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

fn shell(script: &str) -> Command {
    let mut command = Command::new("sh");

    command.args(["-c", script]);
    command
}

#[test]
fn codex_cache_lists_picker_models_by_priority() {
    let json = r#"{"models": [{"slug": "b", "display_name": "B", "visibility": "list", "priority": 2},
        {"slug": "hidden", "visibility": "hide", "priority": 0},
        {"slug": "a", "display_name": "A", "visibility": "list", "priority": 1}]}"#;

    assert_eq!(ids(&codex_cache(json)), ["a", "b"]);
    assert_eq!(codex_cache("not json"), [] as [crate::infra::models::Model; 0]);
}

#[test]
fn claude_codes_answer_has_the_model_of_each_alias() {
    let response = json!({"models": [
        {"value": "default", "resolvedModel": "claude-opus-5-6", "displayName": "Default (recommended)"},
        {"value": "opus", "resolvedModel": "claude-opus-5-6", "displayName": "Opus", "supportedEffortLevels": ["low"]},
        {"displayName": "0 value"}]});
    let models = claude_list(&response);

    assert_eq!(ids(&models), ["default", "opus"]);
    assert_eq!(models[1].exact.as_deref(), Some("claude-opus-5-6"));
    assert_eq!(claude_list(&json!({"error": "x"})), []);
}

#[test]
fn codex_lists_every_page_without_its_hidden_models() {
    let script = r#"read a; echo '{"id":1,"result":{}}'; read b; read c
        echo '{"id":2,"result":{"data":[{"id":"x","model":"gpt-5.5","displayName":"GPT-5.5","upgrade":"gpt-6.1"},{"id":"h","model":"h","hidden":true}],"nextCursor":"2"}}'
        read d; case "$d" in *'"cursor":"2"'*) echo '{"id":3,"result":{"data":[{"id":"gpt-6.1"}],"nextCursor":null}}';; esac; sleep 60"#;
    let models = codex_talk(shell(script)).unwrap();

    assert_eq!(ids(&models), ["gpt-5.5", "gpt-6.1"]);
    assert_eq!(models[0].upgrade.as_deref(), Some("gpt-6.1"));
}

#[test]
fn an_error_answer_or_an_exit_is_an_error() {
    let refused = r#"read a; echo '{"id":1,"error":{"message":"not signed in"}}'; sleep 60"#;

    assert_eq!(codex_talk(shell(refused)).unwrap_err(), "initialize: not signed in");
    assert!(codex_talk(shell("exit 1")).is_err());
}

#[test]
fn stdout_of_a_command_and_its_ids() {
    assert_eq!(
        run(
            &["sh".into(), "-c".into(), "echo a; echo b".into()],
            Duration::from_secs(5)
        )
        .unwrap(),
        "a\nb\n"
    );
    assert_eq!(ids(&lines("a/b\n\n  c/d \nnot a model\n")), ["a/b", "c/d"]);
}

#[test]
#[ignore = "spawns the installed harnesses"]
fn live_read() {
    for harness in harnesses::installed() {
        let at = Instant::now();

        let result = read(harness.name).map(|models| models.into_iter().map(|model| model.id).collect::<Vec<_>>());

        println!("{} ({} ms): {result:?}", harness.name, at.elapsed().as_millis());
    }
}
