use super::*;

fn rule(path: &str, level: Level) -> Rule {
    Rule {
        path: PathBuf::from(path),
        level,
    }
}

/// 0 setting: `read` (the agent writes its checkouts only).
#[test]
fn an_unset_access_reads_everywhere() {
    let access = Access::default();

    let level = access.level(Path::new("/home/ada/other-repo"));

    assert_eq!(level, Level::Read);
    assert_eq!(access.summary(), "read");
}

#[test]
fn the_nearest_rule_wins_over_its_parents_and_the_template() {
    let access = Access {
        template: Some(Template::Private),
        rules: vec![
            rule("/home/ada/work", Level::Read),
            rule("/home/ada/work/site", Level::Write),
        ],
    };

    assert_eq!(access.level(Path::new("/home/ada/work/site/src")), Level::Write);
    assert_eq!(access.level(Path::new("/home/ada/work/api")), Level::Read);
    assert_eq!(access.level(Path::new("/home/ada/notes")), Level::Hidden);
}

#[test]
fn a_thread_rule_replaces_the_default_of_the_same_path() {
    let defaults = Access {
        template: Some(Template::Read),
        rules: vec![rule("/srv/data", Level::Hidden), rule("/srv/logs", Level::Read)],
    };
    let own = Access {
        template: None,
        rules: vec![rule("/srv/data", Level::Write)],
    };

    let access = effective(&defaults, &own);

    assert_eq!(access.template, Some(Template::Read));
    assert_eq!(access.rule(Path::new("/srv/data")), Some(Level::Write));
    assert_eq!(access.rule(Path::new("/srv/logs")), Some(Level::Read));
    assert_eq!(access.summary(), "read · 2 paths");
}

#[test]
fn the_settings_paths_become_rules() {
    let settings = crate::infra::config::Sandbox {
        access: "private".into(),
        write: vec![PathBuf::from("/a")],
        read: vec![PathBuf::from("/b")],
        deny: vec![PathBuf::from("/c")],
        ..Default::default()
    };

    let access = defaults(&settings);

    assert_eq!(access.template, Some(Template::Private));
    assert_eq!(
        access.rules,
        vec![
            rule("/a", Level::Write),
            rule("/b", Level::Read),
            rule("/c", Level::Hidden)
        ]
    );
}

#[test]
fn a_rule_set_to_none_goes() {
    let mut access = Access::default();

    access.set(Path::new("/x"), Some(Level::Read));
    access.set(Path::new("/x"), None);

    assert!(access.is_empty());
}

#[test]
fn access_round_trips_as_lowercase_json() {
    let access = Access {
        template: Some(Template::Read),
        rules: vec![rule("/x", Level::Hidden)],
    };

    let json = serde_json::to_string(&access).unwrap();

    assert_eq!(json, r#"{"template":"read","rules":[{"path":"/x","level":"hidden"}]}"#);
    assert_eq!(serde_json::from_str::<Access>(&json).unwrap(), access);
}

#[test]
fn a_repo_default_sits_between_the_settings_and_the_thread() {
    let repo = std::env::temp_dir().join(format!("codehead-repo-default-{}", std::process::id()));
    let repo_access = Access {
        template: Some(Template::Read),
        rules: vec![rule("/srv/site", Level::Write)],
    };

    set_repo_default(&repo, &repo_access).unwrap();

    let own = Access {
        template: None,
        rules: vec![rule("/srv/site", Level::Hidden)],
    };
    let applied = of_thread(&own, Some(&repo));
    let elsewhere = of_thread(&Access::default(), None);

    set_repo_default(&repo, &Access::default()).unwrap();

    assert_eq!(applied.template, Some(Template::Read));
    assert_eq!(applied.rule(Path::new("/srv/site")), Some(Level::Hidden));
    assert_eq!(elsewhere.template, Some(Template::Read));
    assert!(repo_default(&repo).is_empty());
}

#[test]
fn an_unreadable_defaults_file_is_an_error_a_missing_one_is_empty() {
    let file = std::env::temp_dir().join(format!("codehead-broken-defaults-{}.json", std::process::id()));

    let missing = repo_defaults(&file);

    std::fs::write(&file, "{ \"/srv/site\": ").unwrap();
    let broken = repo_defaults(&file);
    let _ = std::fs::remove_file(&file);

    assert!(missing.is_ok_and(|all| all.is_empty()));
    assert!(broken.is_err());
}
