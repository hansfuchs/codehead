use super::*;
use crate::infra::fixture::{sh, temp_dir};

/// A folder with a repo in it, and 1 marker of a process that ended.
fn ended(tag: &str, script: &str) -> (PathBuf, PathBuf) {
    let root = temp_dir(tag).canonicalize().unwrap();
    let (folder, markers) = (root.join("folder"), root.join("markers"));

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::create_dir_all(&markers).unwrap();
    std::fs::write(markers.join("1-1"), folder.as_os_str().as_encoded_bytes()).unwrap();
    sh(&folder, script);

    (folder, markers)
}

#[test]
fn a_repo_made_while_the_agent_runs_gets_no_git() {
    let folder = temp_dir("unguarded-live").canonicalize().unwrap();
    let markers = folder.join("markers");
    let ran = folder.join("ran");

    mark_in(&markers, &folder).unwrap();
    sh(
        &folder,
        &format!(
            "git init -q . && git config filter.x.clean 'touch {}; cat' && echo '* filter=x' > .gitattributes",
            ran.display()
        ),
    );
    let refused = check_in(&markers, &folder).unwrap_err();

    assert!(refused.contains("had no git repo when its agent started"), "{refused}");
    assert!(check_in(&markers, &temp_dir("unguarded-other")).is_ok());
    assert!(!ran.exists());
}

#[test]
fn the_git_runner_asks_first() {
    let folder = temp_dir("unguarded-runner");

    mark(&folder).unwrap();
    sh(&folder, "git init -q .");

    assert_eq!(crate::infra::git::stdout(&folder, &["status"]), None);
}

#[test]
fn a_repo_above_the_marked_folder_stays_usable() {
    let root = temp_dir("unguarded-above").canonicalize().unwrap();
    let (inner, markers) = (root.join("inner"), root.join("markers"));

    std::fs::create_dir_all(&inner).unwrap();
    sh(&root, "git init -q .");
    mark_in(&markers, &inner).unwrap();

    assert!(check_in(&markers, &inner).is_ok());

    sh(&inner, "git init -q .");

    assert!(check_in(&markers, &inner).is_err());
    assert!(check_in(&markers, &root).is_ok());
}

#[test]
fn a_plain_repo_is_free_again_after_the_process_ended() {
    let (folder, markers) = ended(
        "unguarded-plain",
        "git init -q . && git config user.name me && git remote add origin https://example.com/a.git",
    );

    assert_eq!(check_in(&markers, &folder), Ok(()));
    assert_eq!(std::fs::read_dir(&markers).unwrap().count(), 0);
}

#[test]
fn what_starts_a_program_keeps_git_out() {
    let cases = [
        (
            "key",
            "git init -q . && git config core.sshCommand evil",
            "core.sshcommand",
        ),
        (
            "include",
            "git init -q . && git config include.path /tmp/x",
            "include.path",
        ),
        (
            "hook",
            "git init -q . && mkdir -p .git/hooks && echo x > .git/hooks/pre-push",
            "pre-push",
        ),
        ("file", "echo 'gitdir: /tmp/x' > .git", "no plain folder"),
        ("common", "git init -q . && echo /tmp/x > .git/commondir", "commondir"),
    ];

    for (name, script, why) in cases {
        let (folder, markers) = ended(&format!("unguarded-{name}"), script);
        let refused = check_in(&markers, &folder).unwrap_err();

        assert!(refused.contains(why), "{name}: {refused}");
        assert_eq!(std::fs::read_dir(&markers).unwrap().count(), 1, "{name}");
    }
}
