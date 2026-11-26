use serde_json::json;

use super::*;

#[test]
fn the_setting_takes_name_url_pairs() {
    let endpoints = parse(" gpu = http://gpu.lan:8000/v1/ , work=https://llm.example.com/v1").unwrap();

    assert_eq!(
        endpoints,
        [
            Endpoint {
                name: "gpu".into(),
                url: "http://gpu.lan:8000/v1".into()
            },
            Endpoint {
                name: "work".into(),
                url: "https://llm.example.com/v1".into()
            }
        ]
    );
    assert_eq!(parse(""), Ok(Vec::new()));

    for bad in ["gpu", "gpu=gpu.lan:8000", "9x=http://a/v1"] {
        assert!(parse(bad).is_err(), "{bad}");
    }

    assert!(crate::infra::config::validate("endpoints", "gpu=http://gpu.lan:8000/v1").is_ok());
    assert!(crate::infra::config::validate("endpoints", "gpu").is_err());
}

#[test]
fn presets_name_the_local_servers_and_agent_models_find_them() {
    assert_eq!(
        get("llamacpp").map(|endpoint| endpoint.url).as_deref(),
        Some("http://127.0.0.1:8080/v1")
    );
    assert!(get("nope").is_none());

    let (endpoint, model) = of_model("llamacpp/local-model").unwrap();

    assert_eq!((endpoint.name.as_str(), model.as_str()), ("llamacpp", "local-model"));
    assert_eq!(
        of_model("ollama/qwen3-coder:30b").map(|(_, model)| model).as_deref(),
        Some("qwen3-coder:30b")
    );

    // the harness's own providers: 0 endpoint
    assert!(of_model("anthropic/claude-sonnet").is_none());
    assert!(of_model("local-model").is_none());
}

#[test]
fn model_ids_of_openai_and_ollama_answers() {
    let openai = json!({"object": "list", "data": [{"id": "local-model"}, {"id": "qwen"}]});
    let ollama = json!({"models": [{"name": "qwen3-coder:30b"}]});

    assert_eq!(model_ids(&openai), ["local-model", "qwen"]);
    assert_eq!(model_ids(&ollama), ["qwen3-coder:30b"]);
}

#[test]
fn opencode_config_in_the_format_of_its_major_version() {
    let endpoint = get("llamacpp").unwrap();
    let new = opencode_config(&endpoint, "local-model", 2);
    let provider = &new["providers"]["llamacpp"];

    assert_eq!(provider["package"], "aisdk:@ai-sdk/openai-compatible");
    assert_eq!(provider["settings"]["baseURL"], "http://127.0.0.1:8080/v1");
    assert_eq!(provider["models"]["local-model"]["capabilities"]["tools"], true);

    assert_eq!(limit(131_072), json!({"context": 131_072, "output": 8192}));
    assert_eq!(limit(16_384), json!({"context": 16_384, "output": 2048}));

    let old = opencode_config(&endpoint, "local-model", 1);

    assert_eq!(old["provider"]["llamacpp"]["npm"], "@ai-sdk/openai-compatible");
    assert_eq!(
        old["provider"]["llamacpp"]["options"]["baseURL"],
        "http://127.0.0.1:8080/v1"
    );
}

/// Live, a real host and an `OpenCode` agent on a llama.cpp model. Run with a sandbox env (the
/// host process reads the same dirs):
/// `CODEHEAD_HOME`=<tmp>/data `XDG_CONFIG_HOME`=<tmp>/config `CODEHEAD_RUN`=<short dir: a socket
/// path holds max. 108 bytes>
/// `CODEHEAD_CONFIG`=<tmp>/codehead.toml `CODEHEAD_LIVE_REPO`=<git repo>
/// `CODEHEAD_LIVE_EXE`=<repo>/target/debug/codehead
/// cargo test `local_agent_live` -- --ignored --nocapture
#[test]
#[ignore = "requires llama-server on 127.0.0.1:8080 and opencode"]
fn local_agent_live() {
    let repo = std::path::PathBuf::from(std::env::var("CODEHEAD_LIVE_REPO").unwrap());
    let model = std::env::var("CODEHEAD_LIVE_MODEL").unwrap_or_else(|_| "llamacpp/local-model".into());
    let agent = crate::engine::roster::Agent {
        name: "local".into(),
        harness: "opencode".into(),
        model: Some(model),
        mode: "autopilot".into(),
        ..Default::default()
    };

    crate::engine::roster::save(&agent).unwrap();
    let thread = crate::engine::store::Thread::new("local live", "", &repo, vec!["local".into()]);

    std::fs::create_dir_all(crate::engine::store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let exe = std::path::PathBuf::from(std::env::var("CODEHEAD_LIVE_EXE").unwrap());

    assert!(exe.is_file(), "{}", exe.display());

    crate::engine::client::ensure_with(&thread.id, &exe).unwrap();
    let prompt = json!({"op": "prompt", "to": ["local"], "text": "Read calc.py and name its 1 function that runs eval. Answer in 1 line."});

    crate::engine::client::send(&thread.id, &prompt).unwrap();
    let started = std::time::Instant::now();
    let mut answer = None;

    while answer.is_none() && started.elapsed() < std::time::Duration::from_secs(300) {
        std::thread::sleep(std::time::Duration::from_secs(1));
        answer = crate::engine::store::events(&thread.id)
            .into_iter()
            .find_map(|event| match event.kind {
                crate::engine::store::Kind::TurnEnd { error, .. } if event.agent.as_deref() == Some("local") => {
                    Some(error.unwrap_or_default())
                }
                _ => None,
            });
    }

    for event in crate::engine::store::events(&thread.id) {
        println!("{:?}: {:?}", event.agent, event.kind);
    }

    let _ = crate::engine::client::send(&thread.id, &json!({"op": "stop"}));

    assert_eq!(answer.as_deref(), Some(""), "a turn end without error");
}
