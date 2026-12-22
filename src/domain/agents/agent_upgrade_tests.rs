use super::*;

fn listed(ids: &[&str]) -> Vec<Model> {
    ids.iter()
        .map(|id| Model {
            id: (*id).into(),
            ..Default::default()
        })
        .collect()
}

#[test]
fn only_the_same_words_with_a_higher_version() {
    let list = listed(&[
        "claude-opus-5-6",
        "claude-opus-5-10",
        "claude-sonnet-5-6",
        "gpt-6.1",
        "gpt-6.1-sol",
        "gpt-5-2025-08-07",
        "zai/glm-5.0",
    ]);

    for (from, to) in [
        ("claude-opus-5-5", Some("claude-opus-5-10")),
        ("claude-3-5-sonnet-20241022", Some("claude-sonnet-5-6")),
        ("gpt-5.5-sol", Some("gpt-6.1-sol")),
        ("gpt-5", Some("gpt-6.1")),
        ("gpt-5-mini", None),
        ("gpt-6.1", None),
        ("gpt-7", None),
        ("claude-opus-5-5[1m]", None),
        ("zai/glm-5", None),
        ("opus", None),
        ("", None),
    ] {
        assert_eq!(upgrade_of(from, &list).as_deref(), to, "{from}");
    }

    assert_eq!(upgrade_of("gpt-5", &listed(&["gpt-5-2025-08-07"])), None);
    assert_eq!(upgrade_of("claude-opus-5-5", &[]), None);
}

#[test]
fn an_alias_row_offers_the_model_it_runs() {
    let list = [Model {
        id: "opus".into(),
        exact: Some("claude-opus-5-6".into()),
        ..Default::default()
    }];

    assert_eq!(upgrade_of("claude-opus-5-5", &list).as_deref(), Some("claude-opus-5-6"));
}

#[test]
fn the_providers_successor_counts_only_when_listed() {
    let mut list = listed(&["gpt-5.5-codex", "gpt-6.1-sol", "gpt-5.6-codex"]);

    list[0].upgrade = Some("gpt-6.1-sol".into());

    assert_eq!(upgrade_of("gpt-5.5-codex", &list).as_deref(), Some("gpt-6.1-sol"));

    list[0].upgrade = Some("gpt-9".into());

    assert_eq!(upgrade_of("gpt-5.5-codex", &list).as_deref(), Some("gpt-5.6-codex"));
}

#[test]
fn the_label_is_the_version_or_the_whole_name() {
    assert_eq!(upgrade_label("claude-opus-5-5", "claude-opus-5-6"), "5.6");
    assert_eq!(upgrade_label("gpt-5.5-codex", "gpt-6.1-sol"), "gpt-6.1-sol");
}

#[test]
fn set_model_keeps_the_rest_and_a_later_edit() {
    let agent = roster::Agent {
        name: "upgrade-one".into(),
        harness: "claude".into(),
        model: Some("claude-opus-5-5".into()),
        prompt: Some("reviews rust".into()),
        ..Default::default()
    };

    roster::save(&agent).unwrap();
    set_model("upgrade-one", "claude-opus-5-5", "claude-opus-5-6").unwrap();
    let saved = roster::get("upgrade-one").unwrap();

    assert_eq!(saved.model.as_deref(), Some("claude-opus-5-6"));
    assert_eq!(saved.prompt, agent.prompt);

    assert!(set_model("upgrade-one", "claude-opus-5-5", "claude-opus-5-7").is_err());
    assert_eq!(roster::get("upgrade-one").unwrap().model, saved.model);
}
