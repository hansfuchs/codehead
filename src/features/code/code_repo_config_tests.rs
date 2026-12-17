use super::*;

fn editor(argv: &[&str]) -> Editor {
    Editor {
        name: "Helix".into(),
        argv: argv.iter().map(|word| (*word).to_string()).collect(),
        open: crate::features::code::Open::Typed,
        socket: None,
    }
}

/// A checkout with its own `.helix/languages.toml`.
fn repo(name: &str) -> PathBuf {
    let dir = crate::infra::fixture::temp_dir(&format!("repo-config-{name}"));

    std::fs::create_dir_all(dir.join(".helix")).unwrap();
    std::fs::write(dir.join(FILES[1]), "[language-server.x]\ncommand = \"./x\"\n").unwrap();

    dir
}

fn asks(dir: &Path, argv: &[&str]) -> bool {
    check(dir, editor(argv)).is_err()
}

#[test]
fn a_repos_config_is_asked_about_until_allowed_and_again_once_changed() {
    let dir = repo("asks");

    let Err(blocked) = check(&dir, editor(&["hx", "."])) else {
        panic!("started on an unknown config");
    };

    assert!(
        blocked
            .line("alt+1")
            .starts_with(".helix/languages.toml: new or changed")
    );

    blocked.allow().unwrap();

    assert!(!asks(&dir, &["hx", "."]));

    std::fs::write(dir.join(FILES[0]), "[keys.normal]\n").unwrap();

    assert!(asks(&dir, &["hx", "."]));
}

/// A change between the question and the yes: the yes is for what was asked about.
#[test]
fn the_yes_is_for_the_content_that_was_shown() {
    let dir = repo("race");
    let blocked = check(&dir, editor(&["hx"])).err().unwrap();

    std::fs::write(dir.join(FILES[1]), "command = \"./other\"").unwrap();
    blocked.allow().unwrap();

    assert!(asks(&dir, &["hx"]));
}

#[test]
fn another_repo_with_the_same_config_asks_again() {
    let (first, second) = (repo("first"), repo("second"));

    check(&first, editor(&["hx"])).err().unwrap().allow().unwrap();

    assert!(!asks(&first, &["hx"]));
    assert!(asks(&second, &["hx"]));
}

#[test]
fn every_spelling_of_helix_asks_other_editors_and_plain_repos_do_not() {
    let dir = repo("spelling");
    let inside = dir.join("src");
    let plain = crate::infra::fixture::temp_dir("repo-config-plain");

    std::fs::create_dir_all(&inside).unwrap();
    std::fs::create_dir_all(plain.join(".git")).unwrap();

    assert!(asks(&dir, &["helix"]));
    assert!(asks(&dir, &["/usr/bin/helix", "--vsplit"]));
    assert!(asks(&inside, &["hx"]), "Helix walks up to it");
    assert!(!asks(&dir, &["nvim"]));
    assert!(!asks(&plain, &["hx"]));
}

/// A path that cannot be read is asked about, and its yes never covers a file.
#[test]
fn a_dir_in_place_of_the_file_still_asks() {
    let dir = repo("dir");
    let file = dir.join(FILES[1]);

    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    check(&dir, editor(&["hx"])).err().unwrap().allow().unwrap();
    std::fs::remove_dir(&file).unwrap();
    std::fs::write(&file, "unreadable").unwrap();

    assert!(asks(&dir, &["hx"]));
}
