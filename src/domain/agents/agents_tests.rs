use super::*;

#[test]
fn written_by_us_marks() {
    let raw = "<!-- codehead:style mecha -->\n<!-- codehead:end -->";

    assert!(written_by_us(raw));
    assert_eq!(parse_profile(Some(raw), None).style.as_deref(), Some("mecha"));
    assert!(!written_by_us("plain prompt"));
}

#[test]
fn full_model_names() {
    assert_eq!(model_name("claude-opus-5-5"), "Opus 5.5");
    assert_eq!(model_name("opus"), "Opus", "0 list yet");
    assert_eq!(model_name("opus[1m]"), "Opus (1M)");
    assert_eq!(model_name("claude-opus-4-1-20250805"), "Opus 4.1");
    assert_eq!(model_name("claude-3-5-sonnet-20241022"), "Sonnet 3.5");
    assert_eq!(model_name("gpt-5.5"), "gpt-5.5");
}

use crate::infra::styles::Style;

fn styles() -> Vec<Style> {
    vec![Style {
        id: "mecha".into(),
        name: "MECHA".into(),
        body: "BODY".into(),
    }]
}

#[test]
fn compose_parse_round_trip() {
    let sprite = crate::domain::sprites::from_id("regi:7 eyes=3 speed=0.5");
    let profile = Profile {
        style: Some("mecha".into()),
        voice: "dry.\ncalls the owner boss.".into(),
        prompt: "you review rust.".into(),
        sprite,
    };

    for (harness, global, embedded) in [
        ("claude", Some("MECHA"), false),
        ("claude", None, true),
        ("codex", Some("MECHA"), true),
    ] {
        let raw = compose(&profile, &styles(), harness, global);

        assert_eq!(raw.contains("BODY"), embedded, "{harness} {global:?}");
        assert!(raw.contains("<!-- codehead:handoff -->") && raw.contains("needs harness: <harness> (<tool>)"));
        assert_eq!(parse_profile(Some(&raw), None), profile);
    }
}

#[test]
fn foreign_prompt_is_system_prompt() {
    let profile = parse_profile(Some("be brief"), Some("mecha"));

    assert_eq!(
        profile,
        Profile {
            style: Some("mecha".into()),
            prompt: "be brief".into(),
            ..Profile::default()
        }
    );
    assert_eq!(compose(&Profile::default(), &styles(), "claude", None), "");
}

#[test]
fn effort_keeps_other_keys() {
    let path = std::env::temp_dir().join(format!("codehead-settings-{}.json", std::process::id()));

    std::fs::write(&path, "{\n  \"zeta\": 1,\n  \"alpha\": \"x\"\n}\n").unwrap();
    set_effort_in(&path, Some("high")).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();

    assert!(
        text.find("zeta").unwrap() < text.find("alpha").unwrap()
            && text.find("alpha").unwrap() < text.find("effortLevel").unwrap(),
        "{text}"
    );

    set_effort_in(&path, None).unwrap();

    assert!(!std::fs::read_to_string(&path).unwrap().contains("effortLevel"));

    std::fs::write(&path, "not json").unwrap();

    assert!(set_effort_in(&path, Some("low")).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");

    let _ = std::fs::remove_file(&path);
}

#[test]
fn colors_are_distinct_fit_a_swatch_and_old_names_map() {
    assert!(COLORS.len() >= 20);
    assert!(
        COLORS.iter().all(|name| name.len() <= 10),
        "names fit the 10 columns of a swatch"
    );

    let mut seen = std::collections::HashSet::new();

    for (name, rgb) in PALETTE {
        assert!(seen.insert(rgb), "{name}: duplicate rgb");
    }

    assert_eq!(color(Some("purple")), color(Some("lavender")));
    assert_eq!(color_index("red"), color_index("raspberry"));
    assert_eq!(color(Some("nope")), crate::domain::palette::pal().accent);
}

#[test]
fn colors_are_rgb_not_terminal_slots() {
    for name in COLORS {
        let shade = color(Some(name));

        assert!(matches!(shade, Color::Rgb(..)), "{name}: {shade:?}");
    }
}

#[test]
fn the_harness_field_names_harness_account_and_model() {
    let choice = |harness: Option<&str>, account: Option<&str>, model: Option<&str>| Choice {
        harness: harness.unwrap_or("claude").into(),
        account: account.map(Into::into),
        model: model.map(Into::into),
    };

    assert_eq!(
        split_harness("claude@work/opus"),
        choice(None, Some("work"), Some("opus"))
    );
    assert_eq!(split_harness("codex@home"), choice(Some("codex"), Some("home"), None));
    assert_eq!(split_harness("@work"), choice(None, Some("work"), None));
    assert_eq!(split_harness("claude/default"), choice(None, None, None));
    assert_eq!(split_harness("claude@default"), choice(None, Some("default"), None));
}

#[test]
fn an_account_needs_a_harness_with_accounts_and_a_valid_name() {
    let opencode = known(&split_harness("opencode@work")).unwrap_err();
    let spaced = known(&split_harness("codex@my work")).unwrap_err();

    assert!(opencode.contains("opencode has 0 accounts"), "{opencode}");
    assert!(spaced.contains("account \"my work\""), "{spaced}");
    assert_eq!(known(&split_harness("hermes@work")), Ok(()));
    assert_eq!(known(&split_harness("codex@work/gpt-5.5")), Ok(()));
}

#[test]
fn the_login_names_the_account_and_survives_a_round_trip() {
    let agent = Agent {
        name: "vex".into(),
        harness: "claude".into(),
        account: Some("work".into()),
        model: Some("opus".into()),
        color: None,
        mode: String::new(),
        prompt: None,
        last_seen: None,
        unsandboxed: false,
        skip_model: None,
        space: None,
    };

    assert_eq!(agent.login(), "claude@work");
    assert_eq!(agent.harness_model(), "claude@work/opus");
    assert_eq!(split_harness(&agent.harness_model()).account.as_deref(), Some("work"));
}

#[test]
fn a_claude_account_keeps_the_conversation_and_a_codex_one_starts_fresh() {
    let on = |harness: &str, account: Option<&str>| Agent {
        name: "vex".into(),
        harness: harness.into(),
        account: account.map(String::from),
        model: None,
        color: None,
        mode: String::new(),
        prompt: None,
        last_seen: None,
        unsandboxed: false,
        skip_model: None,
        space: None,
    };

    assert!(same_login(&on("claude", None), &on("claude", Some("work"))));
    assert!(same_login(&on("codex", Some("work")), &on("codex", Some("work"))));
    assert!(!same_login(&on("codex", None), &on("codex", Some("work"))));
    assert!(!same_login(&on("claude", None), &on("codex", None)));
}

#[test]
fn agent_colors_are_dark_on_a_light_scheme() {
    for (index, name) in COLORS.iter().enumerate() {
        let (red, green, blue) = crate::domain::palette::rgb(pastel(index, true));

        assert!(red.max(green).max(blue) < 128, "{name}");
    }
}

fn spec(name: &str, harness: &str) -> Spec {
    Spec {
        name: name.into(),
        harness: harness.into(),
        color: None,
        mode: MODES[0].into(),
        prompt: String::new(),
        mcp: Vec::new(),
        space: None,
    }
}

/// A file codehead cannot read is the owner's text: 0 agent of its name is written over it.
#[test]
fn a_new_agent_never_replaces_a_broken_file() {
    let file = roster::agents_dir().join("brokenfile.toml");

    std::fs::create_dir_all(roster::agents_dir()).unwrap();
    std::fs::write(&file, "name = \"brokenfile\nmode").unwrap();

    let refused = create(&spec("brokenfile", "claude")).unwrap_err();

    assert!(refused.contains("cannot read"), "{refused}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "name = \"brokenfile\nmode");

    let _ = std::fs::remove_file(&file);
}

/// A refused harness leaves the name as it was.
#[test]
fn a_refused_edit_renames_nothing() {
    let agent = roster::Agent {
        name: "keepname".into(),
        harness: "claude".into(),
        ..Default::default()
    };

    roster::save(&agent).unwrap();
    let refused = edit(
        &from_roster(&agent, &HashMap::new(), &[]),
        &spec("othername", "nosuchharness"),
    );

    assert!(refused.is_err());
    assert!(roster::get("keepname").is_some());
    assert!(roster::get("othername").is_none());

    let _ = std::fs::remove_file(roster::agents_dir().join("keepname.toml"));
}

/// Claude's settings as a link into dotfiles: the target is written, the link stays.
#[test]
fn effort_writes_through_a_link() {
    let dir = crate::infra::fixture::temp_dir("effort-link");
    let (target, link) = (dir.join("dotfiles.json"), dir.join("settings.json"));

    std::fs::write(&target, "{}").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();
    set_effort_in(&link, Some("high")).unwrap();

    assert!(link.symlink_metadata().unwrap().file_type().is_symlink());
    assert!(std::fs::read_to_string(&target).unwrap().contains("high"));
}
