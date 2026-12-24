use serde_json::json;

use super::*;

fn api(endpoint: &str, model: &str) -> Spec {
    Spec::Api {
        endpoint: endpoint.into(),
        model: model.into(),
    }
}

#[test]
fn spec_parses_off_default_harness_api_and_agent() {
    assert_eq!(parse(""), Ok(Spec::Default));
    assert_eq!(parse(" off "), Ok(Spec::Off));
    assert_eq!(
        parse("codex:gpt-5-mini"),
        Ok(Spec::Harness {
            name: "codex".into(),
            model: Some("gpt-5-mini".into())
        })
    );
    assert_eq!(
        parse("opencode"),
        Ok(Spec::Harness {
            name: "opencode".into(),
            model: None
        })
    );
    assert_eq!(parse("ada"), Ok(Spec::Agent("ada".into())));

    for bad in ["claude:", "nope:model", "api:", "api:nope:x", "api:ollama:"] {
        assert!(parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn api_spec_keeps_colons_and_slashes_of_the_model() {
    assert_eq!(
        parse("api:ollama:qwen3-coder:30b"),
        Ok(api("http://localhost:11434/v1", "qwen3-coder:30b"))
    );
    assert_eq!(
        parse("api:http://gpu.lan:8000/v1:Qwen/Qwen3-Coder"),
        Ok(api("http://gpu.lan:8000/v1", "Qwen/Qwen3-Coder"))
    );
    assert_eq!(
        parse("api:https://api.example.com/v1/:gpt-x"),
        Ok(api("https://api.example.com/v1", "gpt-x"))
    );

    // a URL without a path: the port and the model cannot be told apart
    assert!(parse("api:http://localhost:11434:qwen3").is_err());
}

#[test]
fn resolve_gives_api_and_harness_runners_with_labels() {
    let runner = resolve(&parse("api:lmstudio:openai/gpt-oss-20b").unwrap())
        .unwrap()
        .unwrap();

    assert_eq!(runner.label(), "api:openai/gpt-oss-20b");
    assert!(!runner.has_tools());

    let runner = resolve(&parse("codex:gpt-5-mini").unwrap()).unwrap().unwrap();

    assert_eq!(runner.label(), "codex/gpt-5-mini");
    assert!(runner.has_tools());
    assert_eq!(resolve(&Spec::Off), Ok(None));
}

#[test]
fn json_object_reads_plain_fenced_and_noted_answers() {
    let want = json!({"groups": []});

    assert_eq!(json_object("{\"groups\": []}"), Some(want.clone()));
    assert_eq!(json_object("```json\n{\"groups\": []}\n```"), Some(want.clone()));
    assert_eq!(json_object("Here it is:\n{\"groups\": []}\nDone."), Some(want));
    assert_eq!(
        json_object("I checked fn a() {} and `if x { y }`.\n{\"n\": 1}\nDone {ok}."),
        Some(json!({"n": 1}))
    );
    assert_eq!(json_object("{\"groups\": [{\"n\": 1}, "), None);
    assert_eq!(json_object("no json"), None);
    assert_eq!(json_object("[1, 2]"), None);
}

#[test]
fn answer_needs_text_and_with_a_schema_an_object() {
    assert_eq!(answer("  ".into(), false), Err("0 answer".into()));
    assert_eq!(answer("{\"a\": 1}".into(), true).unwrap().data, Some(json!({"a": 1})));
    assert!(answer("prose".into(), true).is_err());
    assert!(with_schema("p", Some(&json!({"type": "object"}))).contains("JSON schema"));
    assert_eq!(with_schema("p", None), "p");
}

#[test]
fn claude_answer_takes_structured_output_else_the_result() {
    let out = json!({"is_error": false, "result": "", "structured_output": {"a": 1}}).to_string();

    assert_eq!(cli::claude_answer(&out, true).unwrap().data, Some(json!({"a": 1})));

    let out = json!({"is_error": false, "result": "{\"a\": 2}"}).to_string();

    assert_eq!(cli::claude_answer(&out, true).unwrap().data, Some(json!({"a": 2})));

    let out = json!({"is_error": true, "result": "Not logged in · Please run /login"}).to_string();

    assert_eq!(
        cli::claude_answer(&out, false),
        Err("Not logged in · Please run /login".into())
    );
}

#[test]
fn api_body_has_the_schema_and_content_reads_answer_or_error() {
    let schema = json!({"type": "object"});
    let ask = Ask {
        dir: Path::new("."),
        system: "sys",
        prompt: "do it",
        schema: Some(&schema),
        tools: false,
    };

    let body = api::body("qwen3", &ask);

    assert_eq!(body["model"], "qwen3");
    assert_eq!(body["messages"][0]["content"], "sys");
    assert_eq!(body["response_format"]["json_schema"]["schema"], schema);

    let ok = json!({"choices": [{"message": {"role": "assistant", "content": "hi"}}]}).to_string();

    assert_eq!(api::content(&ok), Ok("hi".into()));
    assert_eq!(
        api::content(&json!({"error": {"message": "model not found"}}).to_string()),
        Err("model not found".into())
    );
    assert_eq!(
        api::content(&json!({"error": "pull it first"}).to_string()),
        Err("pull it first".into())
    );
    assert!(api::content("<html>").unwrap_err().starts_with("not a chat completion"));
}

#[test]
fn acp_permission_allows_reads_only_when_asked() {
    let params = json!({"options": [
        {"optionId": "yes", "kind": "allow_once"},
        {"optionId": "no", "kind": "reject_once"}
    ]});

    assert_eq!(
        acp::permission(&params, true),
        json!({"outcome": "selected", "optionId": "yes"})
    );
    assert_eq!(
        acp::permission(&params, false),
        json!({"outcome": "selected", "optionId": "no"})
    );
    assert_eq!(acp::permission(&json!({}), false), json!({"outcome": "cancelled"}));
}

#[test]
fn job_keys_are_settings() {
    for job in [Job::Review, Job::Classify, Job::Commit, Job::Handoff, Job::Workers] {
        assert!(crate::infra::config::validate(job.key(), "api:vllm:x").is_ok());
        assert!(crate::infra::config::validate(job.key(), "api:x").is_err());
    }
}

fn plain(harness: &str, account: Option<&str>) -> Runner {
    Runner::Harness {
        harness: harness.into(),
        model: None,
        command: None,
        account: account.map(Into::into),
        label: harness.into(),
    }
}

/// A runner with 0 account signs in to the lead agent's account, if it is of the same harness.
#[test]
fn a_thread_side_job_signs_in_to_the_lead_agent_account() {
    let lead = crate::engine::roster::Agent {
        name: "ada".into(),
        harness: "claude".into(),
        account: Some("work".into()),
        ..Default::default()
    };

    let same = plain("claude", None).on_account_of(Some(&lead));
    let other = plain("codex", None).on_account_of(Some(&lead));
    let own = plain("claude", Some("home")).on_account_of(Some(&lead));
    let alone = plain("claude", None).on_account_of(None);

    assert_eq!(same, plain("claude", Some("work")));
    assert_eq!(other, plain("codex", None));
    assert_eq!(own, plain("claude", Some("home")));
    assert_eq!(alone, plain("claude", None));
}

#[test]
fn space_refusal_refuses_an_endpoint_or_agent_of_another_space() {
    let spaces = [
        crate::domain::spaces::Space {
            id: "work".into(),
            mcp: vec!["vllm-work".into()],
            ..Default::default()
        },
        crate::domain::spaces::Space {
            id: "personal".into(),
            ..Default::default()
        },
    ];
    let personal_agent = crate::engine::roster::Agent {
        name: "pip".into(),
        harness: "claude".into(),
        space: Some("personal".into()),
        ..Default::default()
    };

    let endpoint = space_refusal("api:vllm-work:qwen", "personal", &spaces, None);
    let own_endpoint = space_refusal("api:vllm-work:qwen", "work", &spaces, None);
    let url = space_refusal("api:http://host:8000/v1:qwen", "personal", &spaces, None);
    let agent = space_refusal("pip", "work", &spaces, Some(&personal_agent));

    assert_eq!(
        endpoint,
        Err("endpoint vllm-work works for another space only: settings › spaces".into())
    );
    assert_eq!(own_endpoint, Ok(()));
    assert_eq!(url, Ok(()));
    assert!(agent.is_err_and(|error| error.contains("works in space personal only")));
}
