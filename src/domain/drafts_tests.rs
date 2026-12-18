use super::*;

fn with_every_choice() -> Draft {
    Draft {
        id: "a".into(),
        title: "fix the build".into(),
        prompt: "- step 1\n  - nested".into(),
        notes: vec!["x/y.md".into()],
        picks: vec!["amon".into()],
        repo: "/code/acme".into(),
        flows: vec![("amon".into(), "default".into(), 2)],
        device: Some("off".into()),
        space: Some("work".into()),
        issue: Some(crate::domain::issues::Pick {
            repo: "/code/acme".into(),
            kind: crate::infra::trackers::Kind::Github,
            issue: crate::infra::trackers::Issue::default(),
            comments: Vec::new(),
            task: "#12".into(),
        }),
        place_choice: "NewWorktree".into(),
        checkout: true,
        files: vec![("[Image #1]".into(), "/tmp/i.png".into())],
        carry: vec![(Some("ab12".into()), "/t.jsonl".into(), "old thread".into())],
        ..Default::default()
    }
}

#[test]
fn save_load_remove() {
    let dir = std::env::temp_dir().join(format!("codehead-drafts-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let worktree = with_every_choice();

    save(&dir, &worktree).unwrap();
    save(
        &dir,
        &Draft {
            id: "b".into(),
            prompt: "2nd".into(),
            ..Default::default()
        },
    )
    .unwrap();

    // an empty draft: never listed
    save(
        &dir,
        &Draft {
            id: "c".into(),
            ..Default::default()
        },
    )
    .unwrap();
    let all = load(&dir, "b");

    assert_eq!(all.len(), 1);
    assert!(all[0].saved > 0);
    assert_eq!(
        Draft {
            saved: 0,
            ..all[0].clone()
        },
        worktree
    );
    assert_eq!(all[0].name(), "fix the build");
    assert_eq!(
        load(&dir, "")[..]
            .iter()
            .map(super::Draft::name)
            .collect::<Vec<_>>()
            .len(),
        2
    );

    remove(&dir, "a");

    assert_eq!(load(&dir, "b"), [] as [crate::domain::drafts::Draft; 0]);

    let _ = std::fs::remove_dir_all(&dir);
}

/// A broken `access` refuses the draft (the defaults can be wider than the parent's rules); a
/// draft without the key (written before it) takes the defaults.
#[test]
fn a_broken_access_refuses_the_draft_and_a_missing_one_takes_the_defaults() {
    let broken = Draft::parse("a", r#"{"prompt": "x", "access": {"rules": 7}}"#);
    let missing = Draft::parse("b", r#"{"prompt": "x"}"#);

    assert!(broken.is_none());
    assert_eq!(
        missing.map(|draft| draft.access),
        Some(crate::domain::sandbox_access::Access::default())
    );
}
