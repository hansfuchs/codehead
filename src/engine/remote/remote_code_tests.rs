use std::path::{Path, PathBuf};
use std::process::Command;

use super::code::{self, Held};

/// A clone at a local PATH: git reaches it with 0 ssh.
fn local_clone(path: &Path) -> code::BoxClone {
    code::BoxClone {
        url: path.display().to_string(),
        ssh: crate::infra::ssh::git_ssh_command(None),
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-remote-code-{}-{name}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(crate::infra::pushlock::git_bin())
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "init.defaultBranch=main",
        ])
        .args(args)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// A local repo on branch `feat` with 1 commit, the box's clone (fed by a push) and its worktree of `feat`.
struct Setup {
    local: PathBuf,
    clone: PathBuf,
    box_wt: PathBuf,
}

fn setup(name: &str) -> Setup {
    let root = temp(name);
    let local = root.join("local");
    let clone = root.join("clone");
    let box_wt = root.join("box-wt");

    std::fs::create_dir_all(&local).unwrap();
    git(&local, &["init", "-q"]);
    std::fs::write(local.join("a.txt"), "a\n").unwrap();
    git(&local, &["add", "."]);
    git(&local, &["commit", "-q", "-m", "base"]);
    git(&local, &["checkout", "-q", "-b", "feat"]);

    code::init_clone(&clone, "git@forge.example:me/repo.git").unwrap();
    code::push_branch(&local, &local_clone(&clone), "feat").unwrap();
    code::add_worktree(&clone, &box_wt, "feat").unwrap();

    Setup { local, clone, box_wt }
}

#[test]
fn the_box_clone_gets_the_branch_and_keeps_the_forge_url_only_as_push_url() {
    let setup = setup("init");

    let origin = git(&setup.clone, &["config", "remote.origin.url"]);
    let push = git(&setup.clone, &["config", "remote.origin.pushurl"]);
    let file = std::fs::read_to_string(setup.box_wt.join("a.txt")).unwrap();

    assert_eq!(origin, setup.clone.display().to_string());
    assert_eq!(push, "git@forge.example:me/repo.git");
    assert_eq!(file, "a\n");
}

#[test]
fn a_push_while_the_box_is_ahead_keeps_the_box_commits() {
    let setup = setup("ahead");

    std::fs::write(setup.box_wt.join("b.txt"), "b\n").unwrap();
    git(&setup.box_wt, &["add", "."]);
    git(&setup.box_wt, &["commit", "-q", "-m", "box"]);
    let box_head = git(&setup.box_wt, &["rev-parse", "HEAD"]);

    let pushed = code::push_branch(&setup.local, &local_clone(&setup.clone), "feat");

    assert_eq!(pushed, Ok(()));
    assert_eq!(git(&setup.clone, &["rev-parse", "refs/heads/feat"]), box_head);
}

#[test]
fn the_mirror_brings_box_commits_and_uncommitted_files_here() {
    let setup = setup("mirror");
    let url = local_clone(&setup.clone);

    std::fs::write(setup.box_wt.join("b.txt"), "committed\n").unwrap();
    git(&setup.box_wt, &["add", "."]);
    git(&setup.box_wt, &["commit", "-q", "-m", "box"]);
    std::fs::write(setup.box_wt.join("a.txt"), "changed\n").unwrap();
    std::fs::write(setup.box_wt.join("new.txt"), "untracked\n").unwrap();
    code::snapshot(&setup.box_wt, "t1").unwrap();

    let tree = code::mirror(&setup.local, &url, "feat", "t1", None).unwrap();

    assert_eq!(
        git(&setup.local, &["rev-parse", "HEAD"]),
        git(&setup.box_wt, &["rev-parse", "HEAD"])
    );
    assert_eq!(std::fs::read_to_string(setup.local.join("a.txt")).unwrap(), "changed\n");
    assert_eq!(
        std::fs::read_to_string(setup.local.join("new.txt")).unwrap(),
        "untracked\n"
    );
    assert_eq!(git(&setup.local, &["status", "--porcelain"]), "M a.txt\n?? new.txt");
    assert_eq!(code::files_tree(&setup.local).unwrap(), tree);
}

#[test]
fn a_file_the_box_removed_goes_here_too() {
    let setup = setup("removed");
    let url = local_clone(&setup.clone);

    std::fs::write(setup.box_wt.join("tmp.txt"), "x\n").unwrap();
    code::snapshot(&setup.box_wt, "t2").unwrap();
    let first = code::mirror(&setup.local, &url, "feat", "t2", None).unwrap();

    std::fs::remove_file(setup.box_wt.join("tmp.txt")).unwrap();
    code::snapshot(&setup.box_wt, "t2").unwrap();
    let second = code::mirror(&setup.local, &url, "feat", "t2", Some(&first));

    assert!(second.is_ok());
    assert!(!setup.local.join("tmp.txt").exists());
}

#[test]
fn the_owners_edits_here_hold_the_mirror() {
    let setup = setup("held");
    let url = local_clone(&setup.clone);

    std::fs::write(setup.box_wt.join("a.txt"), "box\n").unwrap();
    code::snapshot(&setup.box_wt, "t3").unwrap();
    std::fs::write(setup.local.join("a.txt"), "owner\n").unwrap();

    let held = code::mirror(&setup.local, &url, "feat", "t3", None);

    assert_eq!(held, Err(Held::LocalEdits));
    assert_eq!(std::fs::read_to_string(setup.local.join("a.txt")).unwrap(), "owner\n");
}

#[test]
fn the_forge_refs_reach_the_box_and_its_own_fetch_reads_them() {
    let setup = setup("forge");
    let forge = setup.local.parent().unwrap().join("forge.git");

    git(
        setup.local.parent().unwrap(),
        &["init", "-q", "--bare", &forge.display().to_string()],
    );
    git(&setup.local, &["remote", "add", "origin", &forge.display().to_string()]);
    git(&setup.local, &["push", "-q", "origin", "HEAD:refs/heads/main"]);
    git(&setup.local, &["fetch", "-q", "origin"]);

    code::push_forge_refs(&setup.local, &local_clone(&setup.clone), "origin").unwrap();

    // the box's agent: `git fetch` with 0 key, from its own clone
    git(&setup.box_wt, &["fetch", "-q", "origin"]);

    assert_eq!(
        git(&setup.box_wt, &["rev-parse", "origin/main"]),
        git(&setup.local, &["rev-parse", "origin/main"])
    );
}

/// Archived: the thread has 0 worktree, its work dir is the owner's main checkout. The last mirror stays out of it.
#[test]
fn an_archived_thread_gets_no_mirror() {
    let setup = setup("archived");
    let mut thread = crate::engine::store::Thread::new("t", "", &setup.local, vec!["ada".into()]);

    thread.remote = Some(crate::engine::remote::Remote::default());
    thread.save().expect("save");

    assert!(super::relay::mirror_now(&thread.id).is_err_and(|error| error.contains("worktree")));
}
