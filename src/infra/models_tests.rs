use super::*;

fn ids(models: &[Model]) -> Vec<&str> {
    models.iter().map(|model| model.id.as_str()).collect()
}

#[test]
fn session_models_of_both_shapes() {
    let new = json!({"configOptions": [{"id": "mode", "options": []}, {"id": "model", "currentValue": "b", "options": [
        {"value": "a", "name": "A"}, {"group": "more", "name": "More", "options": [{"value": "b", "name": "B"}]}]}]});

    assert_eq!(
        session_models(&new),
        [
            Model {
                id: "a".into(),
                name: "A".into(),
                ..Default::default()
            },
            Model {
                id: "b".into(),
                name: "B".into(),
                ..Default::default()
            }
        ]
    );

    let old = json!({"models": {"currentModelId": "x", "availableModels": [{"modelId": "x", "name": "X"}, {"modelId": "y"}]}});

    assert_eq!(ids(&session_models(&old)), ["x", "y"]);
    assert_eq!(session_models(&json!({})), [] as [crate::infra::models::Model; 0]);
}

#[test]
fn probe_of_a_fake_acp_agent_and_its_end() {
    // a shell ACP agent: answers initialize and session/new, then hangs; the probe ends it
    let script = r#"read a; echo '{"jsonrpc":"2.0","method":"note","params":{}}'; echo '{"jsonrpc":"2.0","id":1,"result":{}}'; read b; echo '{"jsonrpc":"2.0","id":2,"result":{"sessionId":"s","models":{"availableModels":[{"modelId":"m1","name":"M 1"}]}}}'; sleep 60"#;
    let at = Instant::now();
    let models = acp(&["sh".into(), "-c".into(), script.into()], Duration::from_secs(5)).unwrap();

    assert_eq!(
        models,
        [Model {
            id: "m1".into(),
            name: "M 1".into(),
            ..Default::default()
        }]
    );
    assert!(at.elapsed() < Duration::from_secs(3));

    // 0 answer: the timeout, the process still goes
    let at = Instant::now();
    let error = acp(
        &["sh".into(), "-c".into(), "sleep 60".into()],
        Duration::from_millis(300),
    )
    .unwrap_err();

    assert!(error.starts_with("initialize: 0 answer"), "{error}");
    assert!(at.elapsed() < Duration::from_secs(3));
    assert!(acp(&["/nonexistent/acp".into()], Duration::from_secs(1)).is_err());
}

fn model(id: &str, exact: Option<&str>) -> Model {
    Model {
        id: id.into(),
        exact: exact.map(String::from),
        ..Default::default()
    }
}

#[test]
fn the_form_lists_aliases_with_what_they_run_then_exact_ids() {
    let listed = [
        model("default", Some("claude-opus-5-6")),
        model("opus", Some("claude-opus-5-6")),
        model("sonnet", Some("claude-sonnet-5-6")),
    ];
    let rows = claude(vec!["opus".into(), "sonnet".into()], &listed);

    assert_eq!(ids(&rows), ["opus", "sonnet", "claude-opus-5-6", "claude-sonnet-5-6"]);
    assert_eq!(rows[0].name, "claude-opus-5-6");
    assert_eq!(rows[2].name, "Opus 5.6 · pinned");
}

#[test]
fn a_new_family_is_an_alias_with_0_new_codehead() {
    assert_eq!(claude_aliases(), ["fable", "opus", "sonnet", "haiku"], "0 list yet");

    show(
        "claude",
        Entry {
            at: 1,
            models: vec![
                model("default", Some("claude-saga-6")),
                model("saga", Some("claude-saga-6")),
            ],
        },
    );

    assert_eq!(claude_aliases(), ["saga"]);
    assert_eq!(exact("saga").as_deref(), Some("claude-saga-6"));
    assert_eq!(crate::domain::agents::model_name("saga[1m]"), "Saga 6 (1M)");
}

#[test]
fn two_logins_stored_at_once_keep_both() {
    let work = std::thread::spawn(|| store("codex@both", vec![model("work", None)]));

    store("codex-both", vec![model("own", None)]);
    work.join().unwrap();
    let all = load();

    assert_eq!(ids(&all["codex@both"].models), ["work"]);
    assert_eq!(ids(&all["codex-both"].models), ["own"]);
}

#[test]
fn unsafe_ids_never_reach_a_command_line() {
    let kept = store(
        "unsafe",
        vec![model("--yolo", None), model("a\nb", None), model("ok", Some("-x"))],
    );

    assert_eq!(kept.models, [model("ok", None)]);
}

#[test]
fn a_fresh_list_counts_unless_forced_and_a_failed_read_keeps_it() {
    let failing: fn(&str) -> Result<Vec<Model>, String> = |_| Err("offline".into());

    store("codex@fresh", vec![model("opus", None)]);

    assert_eq!(ids(&refresh("codex@fresh", false, failing).unwrap().models), ["opus"]);
    assert_eq!(refresh("codex@fresh", true, failing).unwrap_err(), "offline");
    assert_eq!(ids(&load()["codex@fresh"].models), ["opus"]);

    let old = |hours: u64| Entry {
        at: crate::engine::now_secs() - hours * 3600,
        models: Vec::new(),
    };

    assert!(!fresh("codex@fresh", &old(1)) && fresh("gemini", &old(1)) && !fresh("gemini", &old(25)));
}

#[test]
fn a_list_of_an_older_codehead_loads() {
    let old: Lists =
        serde_json::from_str(r#"{"codex": {"at": 1, "models": [{"id": "gpt-5.5", "name": "GPT"}]}}"#).unwrap();

    assert_eq!(ids(&old["codex"].models), ["gpt-5.5"]);
}
