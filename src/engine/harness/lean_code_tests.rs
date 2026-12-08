use super::*;

#[test]
fn each_level_but_off_gets_the_rules() {
    for level in [LeanCode::Lite, LeanCode::Full, LeanCode::Ultra] {
        let text = block(level);

        assert!(
            text.contains("# Code changes") && text.contains("Never cut:"),
            "{level:?}"
        );
    }

    assert_eq!(block(LeanCode::Off), "");
}

#[test]
fn lite_and_ultra_add_their_line() {
    let lite = block(LeanCode::Lite);
    let ultra = block(LeanCode::Ultra);
    let full = block(LeanCode::Full);

    assert!(lite.contains("Level lite") && ultra.contains("Level ultra"));
    assert!(!full.contains("Level "));
}

#[test]
fn the_rules_name_0_upstream_project() {
    let text = block(LeanCode::Ultra).to_lowercase();

    assert!(!text.contains("ponytail"));
}

#[test]
fn an_enabled_claude_plugin_is_found() {
    let on = r#"{"enabledPlugins": {"ponytail@ponytail": true}}"#;
    let off = r#"{"enabledPlugins": {"ponytail@ponytail": false, "other@x": true}}"#;

    assert!(plugin_enabled(on));
    assert!(!plugin_enabled(off));
    assert!(!plugin_enabled("not json"));
}

#[test]
fn parse_takes_the_4_levels_only() {
    assert_eq!(LeanCode::parse(" ultra "), Some(LeanCode::Ultra));
    assert_eq!(LeanCode::parse("off"), Some(LeanCode::Off));
    assert_eq!(LeanCode::parse("max"), None);
}

#[test]
fn the_subagent_hook_hands_over_the_rules_of_its_level() {
    let hook = subagent_hook(std::path::Path::new("/opt/it's/codehead"), LeanCode::Ultra);
    let command = hook["SubagentStart"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap_or_default();
    let output = hook_output(&block(LeanCode::Ultra));

    assert_eq!(command, r"'/opt/it'\''s/codehead' lean-code ultra");
    assert_eq!(output["hookSpecificOutput"]["hookEventName"], "SubagentStart");
    assert!(
        output["hookSpecificOutput"]["additionalContext"]
            .as_str()
            .is_some_and(|text| text.starts_with("# Code changes"))
    );
}
