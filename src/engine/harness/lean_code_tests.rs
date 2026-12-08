use super::*;

#[test]
fn each_level_but_off_gets_the_rules() {
    for level in [LeanCode::Lite, LeanCode::Full, LeanCode::Ultra] {
        let text = block(level, false);

        assert!(
            text.contains("# Code changes") && text.contains("Never cut:"),
            "{level:?}"
        );
    }

    assert_eq!(block(LeanCode::Off, false), "");
}

#[test]
fn lite_and_ultra_add_their_line() {
    let lite = block(LeanCode::Lite, false);
    let ultra = block(LeanCode::Ultra, false);
    let full = block(LeanCode::Full, false);

    assert!(lite.contains("Level lite") && ultra.contains("Level ultra"));
    assert!(!full.contains("Level "));
}

#[test]
fn the_rules_name_0_upstream_project() {
    let text = block(LeanCode::Ultra, false).to_lowercase();

    assert!(!text.contains("ponytail"));
}

#[test]
fn an_enabled_claude_plugin_drops_the_block() {
    let on = r#"{"enabledPlugins": {"ponytail@ponytail": true}}"#;
    let off = r#"{"enabledPlugins": {"ponytail@ponytail": false, "other@x": true}}"#;

    assert!(plugin_enabled(on));
    assert!(!plugin_enabled(off));
    assert!(!plugin_enabled("not json"));
    assert_eq!(block(LeanCode::Full, true), "");
}

#[test]
fn parse_takes_the_4_levels_only() {
    assert_eq!(LeanCode::parse(" ultra "), Some(LeanCode::Ultra));
    assert_eq!(LeanCode::parse("off"), Some(LeanCode::Off));
    assert_eq!(LeanCode::parse("max"), None);
}
