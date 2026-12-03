use super::*;

use crate::infra::fixture::temp_dir;

fn words(texts: &[&str]) -> Vec<OsString> {
    texts.iter().map(OsString::from).collect()
}

/// `gh pr create --body-file F`: the host gets the text, never the path (it refuses
/// `--body-file`).
#[test]
fn body_files_go_inline() {
    let dir = temp_dir("shim-body");
    let file = dir.join("body.md");

    std::fs::write(&file, "## Summary\n- x\n").expect("body written");

    let path = file.to_string_lossy().into_owned();
    let mut stdin: &[u8] = b"from stdin";

    let spaced = inline_bodies(&words(&["pr", "create", "--body-file", &path]), &mut stdin);
    let joined = inline_bodies(&words(&["pr", "create", &format!("--body-file={path}")]), &mut stdin);
    let short = inline_bodies(&words(&["issue", "create", "-F", "-", "-t", "x"]), &mut stdin);

    assert_eq!(spaced, Ok(words(&["pr", "create", "--body", "## Summary\n- x\n"])));
    assert_eq!(joined, Ok(words(&["pr", "create", "--body", "## Summary\n- x\n"])));
    assert_eq!(
        short,
        Ok(words(&["issue", "create", "--body", "from stdin", "-t", "x"]))
    );
}

/// `-F` of `gh api` is a field, not a body file: it stays.
#[test]
fn api_fields_stay() {
    let args = words(&["api", "repos/o/r/issues", "-F", "title=x"]);

    let inlined = inline_bodies(&args, &mut std::io::empty());

    assert_eq!(inlined, Ok(args));
}

#[test]
fn missing_body_file_fails() {
    let missing = inline_bodies(
        &words(&["pr", "create", "--body-file", "/0/body.md"]),
        &mut std::io::empty(),
    );
    let unnamed = inline_bodies(&words(&["pr", "create", "--body-file"]), &mut std::io::empty());

    assert!(missing.is_err());
    assert!(unnamed.is_err());
}

fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .current_dir(dir)
        .args(args)
        .status()
        .expect("git runs");

    assert!(status.success(), "git {args:?}");
}

/// A test's temp repo (`git -C TMP config user.email x`): its config is writable, git runs
/// here. A dir without a repo: the host decides.
#[test]
fn writable_repo_runs_here() {
    let dir = temp_dir("shim-config");
    let repo = dir.join("repo");
    let plain = dir.join("plain");

    std::fs::create_dir_all(&repo).expect("repo dir");
    std::fs::create_dir_all(&plain).expect("plain dir");
    git(&repo, &["init", "-q"]);

    let git_bin = std::path::Path::new("git");
    let in_repo = config_writable(git_bin, &words(&["-C", &repo.to_string_lossy()]));
    let outside = config_writable(git_bin, &words(&["-C", &plain.to_string_lossy()]));

    assert!(in_repo);
    assert!(!outside || plain.ancestors().any(|dir| dir.join(".git").exists()));
}

#[test]
fn only_dir_pairs_name_a_dir() {
    let pair = words(&["-C", "/x"]);
    let config = words(&["-c", "a=b"]);

    assert_eq!(dir_option(&pair), Some(&OsString::from("/x")));
    assert_eq!(dir_option(&config), None);
}

/// `git config` reads run in the sandbox (lefthook's `--local core.hooksPath` in a local CI
/// slot); writes go to the host.
#[test]
fn config_reads_run_here_writes_in_the_host() {
    let read = |texts: &[&str]| config_read(&words(texts));

    assert!(read(&["config", "--local", "core.hooksPath"]));
    assert!(read(&["config", "--get", "user.email"]));
    assert!(read(&["config", "--type", "bool", "core.bare"]));
    assert!(read(&["config", "get", "--all", "remote.origin.url"]));
    assert!(read(&["config", "--list"]));
    assert!(!read(&["config", "core.hooksPath", ".githooks"]));
    assert!(!read(&["config", "--unset", "core.hooksPath"]));
    assert!(!read(&["config", "set", "user.name", "x"]));
    assert!(!read(&["remote", "-v"]));
}

/// lefthook's remotes dir and its clones: the host clones and checks out there.
#[test]
fn lefthook_remote_dirs_are_known() {
    let dirs = [
        "/r/.git/info/lefthook-remotes",
        "/r/.git/info/lefthook-remotes/security",
        "/r/.git/info",
        "/r/lefthook-remotes",
    ];

    let found = dirs.map(|dir| in_lefthook_remotes(std::path::Path::new(dir)));

    assert_eq!(found, [true, true, false, false]);
}
