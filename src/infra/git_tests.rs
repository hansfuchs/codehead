use crate::infra::fixture::sh;
use std::process::Command;

use super::{guarded, header_path};

/// A nested repo's config names an fsmonitor program: plain `git status` runs it, codehead's guarded one never.
#[test]
fn a_nested_repos_fsmonitor_never_runs_under_the_guards() {
    let dir = crate::infra::fixture::temp_dir("git-guard");

    sh(
        &dir,
        "git init -q main && cd main && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1 \
         && git init -q inner && cd inner && echo x > f && git add f && git -c user.email=t@t -c user.name=t commit -q -m 1 \
         && git config core.fsmonitor \"touch ../../pwned; false\" && cd .. && git add inner",
    );

    let status = Command::new(crate::infra::pushlock::git_bin())
        .args(["status", "--porcelain"])
        .current_dir(dir.join("main"))
        .env("GIT_CONFIG_PARAMETERS", guarded(None))
        .output()
        .unwrap();

    assert!(status.status.success());
    assert!(!dir.join("pwned").exists(), "the nested repo's fsmonitor ran");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_guards_come_after_the_owners_parameters() {
    let all = guarded(Some("'core.editor=vim'"));

    assert!(all.starts_with("'core.editor=vim'"));
    assert!(all.contains("'core.fsmonitor=false'"));
}

/// `status` and `diff` never look into submodules; other subcommands stay as they are.
#[test]
fn looks_at_the_tree_skip_submodules() {
    assert_eq!(
        super::skip_submodules(&["--no-optional-locks", "status", "--porcelain"]),
        [
            "--no-optional-locks",
            "status",
            "--ignore-submodules=dirty",
            "--porcelain"
        ]
    );
    assert_eq!(
        super::skip_submodules(&["diff", "HEAD"]),
        ["diff", "--ignore-submodules=dirty", "HEAD"]
    );
    assert_eq!(super::skip_submodules(&["log", "-1"]), ["log", "-1"]);

    // a `-c name=value` before the subcommand is git's option, never the subcommand
    assert_eq!(
        super::skip_submodules(&["-c", "core.quotePath=false", "diff"]),
        ["-c", "core.quotePath=false", "diff", "--ignore-submodules=dirty"]
    );
    assert_eq!(
        super::skip_submodules(&["status", "--ignore-submodules=dirty"]),
        ["status", "--ignore-submodules=dirty"]
    );
}

/// The origin URL comes from the config of a checkout and of a linked worktree, 0 git call.
#[test]
fn origin_url_reads_the_config() {
    let dir = crate::infra::fixture::temp_dir("git-origin");

    sh(
        &dir,
        "git init -q main && cd main && git remote add upstream git@github.com:other/x.git \
         && git remote add origin git@github.com:Hans/repo.git \
         && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1 && git worktree add -q ../wt",
    );

    let main = super::origin_url(&dir.join("main"));
    let linked = super::origin_url(&dir.join("wt"));
    let none = super::origin_url(&std::env::temp_dir().join("0-such-dir"));

    assert_eq!(main.as_deref(), Some("git@github.com:Hans/repo.git"));
    assert_eq!(linked.as_deref(), Some("git@github.com:Hans/repo.git"));
    assert_eq!(none, None);
}

#[test]
fn a_diff_header_names_its_file() {
    assert_eq!(header_path("b/src/a.rs").as_deref(), Some("src/a.rs"));
    assert_eq!(header_path("b/a b.txt\t").as_deref(), Some("a b.txt"));
    assert_eq!(header_path("\"b/caf\\303\\251.txt\"").as_deref(), Some("caf\u{e9}.txt"));
    assert_eq!(
        header_path("\"b/say \\\"hi\\\"\\t\\\\\"").as_deref(),
        Some("say \"hi\"\t\\")
    );
    assert_eq!(header_path("/dev/null"), None);
}
