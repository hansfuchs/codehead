use super::*;

#[test]
fn steps_round_trip_through_front_matter() {
    let step = Step {
        name: "x".into(),
        description: "d".into(),
        gate: true,
        done: "it is done".into(),
        needs: vec!["skill:code-review".into(), "mcp:gh".into()],
        text: "line 1\n\nline 2".into(),
        ..Default::default()
    };

    assert_eq!(parse_step("x", &render_step(&step)), step);

    // 0 front matter: all body
    assert_eq!(parse_step("y", "just text").text, "just text");
}

/// Roles are gone: an old step / sequence file with roles parses, its role gives a warning (the
/// step runs on the sequence's agent), a save drops it.
#[test]
fn old_roles_parse_warn_and_go_on_save() {
    let step = parse_step("rev", "---\nrole: reviewer\ngate: true\n---\nreview it");

    assert_eq!(step.old_role.as_deref(), Some("reviewer"));
    assert!(!render_step(&step).contains("role"), "{}", render_step(&step));

    let sequence = parse_sequence("t", "name = \"t\"\nroles = [\"lead\", \"tester\"]\n[[step]]\ntext = \"a\"\nrole = \"tester\"\n[[step]]\ntext = \"b\"\nrole = \"lead\"\n").unwrap();
    let nodes = resolve(&sequence, &Library::default());

    assert_eq!(
        nodes[0].errors,
        vec!["role tester: roles are gone, the step runs on the sequence's agent".to_string()]
    );
    assert!(nodes[1].errors.is_empty(), "role lead: 0 warning");

    let text = render_sequence(&sequence).unwrap();

    assert!(!text.contains("role"), "{text}");
}

#[test]
fn every_builtin_parses_and_resolves_without_errors() {
    let lib = Library::load(None);

    let builtin = lib
        .sequences
        .iter()
        .filter(|sequence| sequence.layer == Layer::Builtin)
        .count();

    assert_eq!(builtin, BUILTIN_SEQUENCES.len(), "{:?}", lib.errors);
    assert!(lib.errors.is_empty(), "{:?}", lib.errors);

    for sequence in &lib.sequences {
        for node in resolve(sequence, &lib) {
            assert!(
                node.errors.is_empty(),
                "{}: {}: {:?}",
                sequence.slug,
                node.id,
                node.errors
            );

            // codehead runs a check step and decides an if step: 0 text to send
            let sent = node.kind == Kind::Agent;

            assert!(
                !sent || !node.text.is_empty(),
                "{}: {} has 0 text",
                sequence.slug,
                node.id
            );
        }
    }

    // the owner is never asked unless a loop runs out: 0 gate, 0 loop in a built-in sequence
    for sequence in lib.sequences.iter().filter(|sequence| sequence.layer == Layer::Builtin) {
        for node in resolve(sequence, &lib) {
            assert!(!node.gate && node.loops.is_none(), "{}: {}", sequence.slug, node.id);
        }
    }

    let nodes = resolve(lib.sequence("default").unwrap(), &lib);
    let checks: Vec<&str> = nodes.iter().map(|node| node.check.as_str()).collect();

    assert_eq!(checks, ["", "checks"]);
}

#[test]
fn kinds_add_steps_to_the_default_pipeline() {
    let lib = Library::load(None);

    let ids = |slug: &str| -> Vec<String> {
        resolve(lib.sequence(slug).unwrap(), &lib)
            .into_iter()
            .map(|node| node.id)
            .collect()
    };

    assert_eq!(ids("default"), ["plan", "implement"]);
    assert_eq!(
        ids("thorough"),
        ["plan", "scrutinize-plan", "implement", "review", "reviewed"]
    );
    assert_eq!(ids("bug-fix"), ["fix"]);
    assert_eq!(ids("audit"), ["audit"]);
}

#[test]
fn builtin_sequences_name_only_builtin_shortcuts() {
    let _g = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_file(crate::domain::shortcuts::path());
    let lib = Library::load(None);

    for sequence in lib.sequences.iter().filter(|sequence| sequence.layer == Layer::Builtin) {
        for node in resolve(sequence, &lib) {
            assert_eq!(
                unknown_shortcuts(&node.text),
                Vec::<String>::new(),
                "{}: {}",
                sequence.slug,
                node.id
            );
        }
    }

    let thorough = resolve(lib.sequence("thorough").unwrap(), &lib);
    let review = thorough.iter().find(|node| node.id == "review").unwrap();

    assert!(thorough.iter().all(|node| node.errors.is_empty()), "{thorough:#?}");

    assert!(crate::domain::shortcuts::expand(&review.text).contains("another agent"));
}

#[test]
fn step_check_reads_both_front_matter_forms() {
    let colon = parse_step("a", "---\ncheck: cargo test -- --test-threads=1\n---\ntext");
    let equals = parse_step("b", "---\ncheck = \"just check\"\n---\ntext");

    assert_eq!(colon.check, "cargo test -- --test-threads=1");
    assert_eq!(equals.check, "just check");
    assert!(render_step(&colon).contains("check: cargo test -- --test-threads=1\n"));
}

#[test]
fn loops_must_go_up_and_targets_must_exist() {
    let sequence = parse_sequence(
        "t",
        r#"name = "t"
[[step]]
text = "a"
loop = { to = "b" }
[[step]]
id = "b"
text = "b"
gate = { back = "nowhere" }
"#,
    )
    .unwrap();
    let nodes = resolve(&sequence, &Library::default());

    assert!(nodes[0].loops.is_none() && !nodes[0].errors.is_empty());
    assert!(nodes[1].gate && nodes[1].edges.is_empty() && !nodes[1].errors.is_empty());
    assert_eq!(nodes[0].id, "step-1");
    assert_eq!(nodes[0].title, "a");
}

#[test]
fn user_layer_wins_and_rename_and_delete_keep_sequences_whole() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(user_dir("steps").parent().unwrap());
    let lib = Library::load(None);

    // edit of a built-in: a user file over it
    let mut step = lib.step("report").unwrap().clone();

    step.text = "my report".into();
    lib.save_step(&step).unwrap();
    let lib = Library::load(None);

    assert_eq!(lib.step("report").unwrap().text, "my report");
    assert!(lib.step("report").unwrap().edited);

    lib.remove_step_file("report", Layer::User).unwrap();

    // a user step in a user sequence: rename, then delete → one-off node with its text
    let lib = Library::load(None);

    lib.save_step(&Step {
        name: "mine".into(),
        text: "do mine".into(),
        layer: Layer::User,
        ..Default::default()
    })
    .unwrap();
    let sequence = Sequence {
        slug: "my-sequence".into(),
        name: "my sequence".into(),
        steps: vec![Node {
            uses: Some("mine".into()),
            ..Default::default()
        }],
        layer: Layer::User,
        ..Default::default()
    };

    lib.save_sequence(&sequence).unwrap();
    let lib = Library::load(None);

    assert_eq!(lib.users_of("mine").len(), 1);

    lib.rename_step("mine", "ours").unwrap();
    let lib = Library::load(None);

    assert_eq!(
        lib.sequence("my-sequence").unwrap().steps[0].uses.as_deref(),
        Some("ours")
    );
    assert_eq!(lib.delete_step("ours").unwrap(), 1);

    let lib = Library::load(None);
    let node = &lib.sequence("my-sequence").unwrap().steps[0];

    assert_eq!((node.uses.as_deref(), node.text.as_deref()), (None, Some("do mine")));

    // promote it back
    let (promoted_step, promoted_node) = promote(node, "again");

    assert_eq!(
        (promoted_step.text.as_str(), promoted_node.uses.as_deref()),
        ("do mine", Some("again"))
    );

    let _ = std::fs::remove_dir_all(user_dir("steps").parent().unwrap());

    drop(env_lock);
}

/// A file in the old `flows/` dir loads; its first save moves it to `sequences/`.
#[test]
fn an_old_sequences_file_loads_and_its_save_moves_it() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let _ = std::fs::remove_dir_all(user_dir("steps").parent().unwrap());
    let (old, new) = (
        user_dir(OLD_SEQUENCES).join("mine.toml"),
        user_dir(SEQUENCES).join("mine.toml"),
    );

    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::write(&old, "name = \"mine\"\n[[step]]\ntext = \"a\"\n").unwrap();
    let lib = Library::load(None);
    let sequence = lib.sequence("mine").unwrap().clone();

    let moved = lib.save_sequence(&sequence).unwrap();
    let again = lib.save_sequence(&sequence).unwrap();

    assert_eq!((old.exists(), new.exists()), (false, true));
    assert_eq!((moved, again), (Some(old), None));
    assert_eq!(Library::load(None).sequence("mine").unwrap().steps.len(), 1);

    let _ = std::fs::remove_dir_all(user_dir("steps").parent().unwrap());

    drop(env_lock);
}

#[test]
fn slugs_and_titles() {
    assert_eq!(slug("Migration / Upgrade"), "migration-upgrade");
    assert_eq!(
        node_title(&Node {
            text: Some("\n  update CHANGELOG.md\nmore".into()),
            ..Default::default()
        }),
        "update CHANGELOG.md"
    );
}

/// Built-in steps and sequences name the agent's tool as it is listed now: `sequence`, not `sequence`.
#[test]
fn builtin_texts_name_the_sequence_tool() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/engine/sequences/builtin");

    let files = ["steps", "sequences"]
        .iter()
        .flat_map(|dir| std::fs::read_dir(root.join(dir)).unwrap())
        .map(|entry| entry.unwrap().path());

    for path in files {
        let text = std::fs::read_to_string(&path).unwrap();

        assert!(!text.contains("`flow`"), "{}", path.display());
    }
}
