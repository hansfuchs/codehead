use super::{add_subscription, adopt, remove, save, untouched_seed};
use crate::domain::spaces::{Space, load, seed};
use crate::infra::fixture::temp_dir;

#[test]
fn save_writes_only_the_changed_keys_and_keeps_comments() {
    let dir = temp_dir("spaces-file-save");
    let text = "# my work\nname = \"work\"\ncolor = \"sky\"\nextra = 1\n[github]\nuser = \"me\"\n";

    std::fs::write(dir.join("work.toml"), text).unwrap();

    let before = load(&dir).unwrap().remove(0);
    let mut after = before.clone();

    after.name = "Work".into();
    after.github.owners = vec!["acme".into()];
    after.git.email = "me@acme.com".into();
    save(&dir, &before, &after).unwrap();
    let written = std::fs::read_to_string(dir.join("work.toml")).unwrap();

    assert!(written.starts_with("# my work\nname = \"Work\"\n"), "{written}");
    assert!(
        written.contains("color = \"sky\"\nextra = 1"),
        "keys it does not know stay: {written}"
    );
    assert!(written.contains("owners = [\"acme\"]"), "{written}");
    assert_eq!(load(&dir).unwrap()[0], after);
}

#[test]
fn save_puts_the_file_back_when_the_check_fails() {
    let dir = temp_dir("spaces-file-check");

    std::fs::write(dir.join("work.toml"), "subscriptions = [\"claude@work\"]\n").unwrap();
    std::fs::write(dir.join("personal.toml"), "name = \"personal\"\n").unwrap();

    let before = load(&dir).unwrap().remove(0);
    let mut after = before.clone();

    after.subscriptions = vec!["claude@work".into()];
    let error = save(&dir, &before, &after).unwrap_err();

    assert!(error.contains("in 2 spaces"), "{error}");
    assert_eq!(
        std::fs::read_to_string(dir.join("personal.toml")).unwrap(),
        "name = \"personal\"\n"
    );
}

#[test]
fn save_of_a_new_space_writes_its_file() {
    let dir = temp_dir("spaces-file-new");
    let after = Space {
        id: "lab".into(),
        name: "lab".into(),
        roots: vec!["/tmp/lab".into()],
        ..Space::default()
    };

    save(
        &dir,
        &Space {
            id: "lab".into(),
            ..Space::default()
        },
        &after,
    )
    .unwrap();

    assert_eq!(load(&dir).unwrap(), [after]);

    remove(&dir, "lab").unwrap();

    assert_eq!(load(&dir).unwrap(), []);
}

#[test]
fn untouched_seed_knows_a_shipped_file_from_an_edited_one() {
    let dir = temp_dir("spaces-file-seed").join("spaces");

    seed(&dir, &["claude@work".into()]).unwrap();

    assert!(untouched_seed(&dir, "work"));
    assert!(untouched_seed(&dir, "personal"));

    // as older versions shipped it
    std::fs::write(dir.join("work.toml"), "name = \"work\"\ncolor = \"sky\"\n").unwrap();

    assert!(untouched_seed(&dir, "work"));

    std::fs::write(
        dir.join("work.toml"),
        "name = \"work\"\ncolor = \"sky\"\nroots = [\"/w\"]\n",
    )
    .unwrap();

    assert!(!untouched_seed(&dir, "work"));
    assert!(!untouched_seed(&dir, "lab"));
}

/// The folder goes into `roots`, the origin owner into `github.owners` only when 0 other space lists it.
#[test]
fn adopt_adds_the_folder_and_an_unlisted_owner() {
    let dir = temp_dir("spaces-file-adopt");
    let repo = temp_dir("spaces-file-adopt-repo");

    std::fs::write(dir.join("personal.toml"), "name = \"personal\"\ncolor = \"mauve\"\n").unwrap();
    std::fs::write(
        dir.join("work.toml"),
        "name = \"work\"\ncolor = \"sky\"\n[github]\nowners = [\"acme\"]\n",
    )
    .unwrap();

    adopt(&dir, "personal", &repo, Some(("github.com", "hans"))).unwrap();
    adopt(&dir, "personal", &repo, Some(("github.com", "acme"))).unwrap();
    let personal = load(&dir)
        .unwrap()
        .into_iter()
        .find(|space| space.id == "personal")
        .unwrap();

    assert_eq!(
        personal.roots,
        vec![crate::infra::paths::tilde(repo.canonicalize().unwrap())]
    );
    assert_eq!(personal.github.owners, vec!["hans".to_string()]);
}

#[test]
fn add_subscription_refuses_a_key_of_another_space() {
    let dir = temp_dir("spaces-file-subscription");

    std::fs::write(dir.join("personal.toml"), "name = \"personal\"\ncolor = \"mauve\"\n").unwrap();
    std::fs::write(
        dir.join("work.toml"),
        "name = \"work\"\ncolor = \"sky\"\nsubscriptions = [\"codex@work\"]\n",
    )
    .unwrap();

    let taken = add_subscription(&dir, "personal", "codex@work");

    add_subscription(&dir, "personal", "codex@personal").unwrap();
    let personal = load(&dir)
        .unwrap()
        .into_iter()
        .find(|space| space.id == "personal")
        .unwrap();

    assert!(taken.is_err());
    assert_eq!(personal.subscriptions, vec!["codex@personal".to_string()]);
}

/// The settings page holds the space as it was: a repo a thread added since then stays.
#[test]
fn save_keeps_what_another_writer_added_to_a_list() {
    let dir = temp_dir("spaces-file-merge");

    std::fs::write(dir.join("work.toml"), "roots = [\"/a\", \"/b\"]\n").unwrap();
    let before = load(&dir).unwrap().remove(0);
    let mut after = before.clone();

    std::fs::write(dir.join("work.toml"), "roots = [\"/a\", \"/b\", \"/adopted\"]\n").unwrap();
    after.roots = vec!["/b".into(), "/c".into()];
    save(&dir, &before, &after).unwrap();

    assert_eq!(load(&dir).unwrap()[0].roots, ["/b", "/adopted", "/c"]);
}
