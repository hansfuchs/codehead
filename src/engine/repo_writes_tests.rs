use super::*;

use crate::infra::fixture::{sh, temp_dir};

fn strings(line: &str) -> Vec<String> {
    line.split_whitespace().map(String::from).collect()
}

fn pair(key: &str, value: &str) -> (String, String) {
    (key.to_string(), value.to_string())
}

/// A repo `app` in a temp dir with a branch `free` and a worktree `peer` on branch `peer`.
fn repo(tag: &str) -> PathBuf {
    let dir = temp_dir(tag).canonicalize().unwrap();

    sh(
        &dir,
        "git init -q -b main app && cd app && git commit -q --allow-empty -m init && git branch free \
         && git worktree add -q -b peer ../peer",
    );
    dir
}

#[test]
fn branch_writes_run_but_never_touch_remote_refs_or_rename_a_checked_out_branch() {
    let dir = repo("writes-branch");
    let root = dir.join("app");
    let gate = |line: &str| gate_with(&strings(line), &root, &root, &Vec::new).map(|(gate, _)| gate);

    assert_eq!(gate("branch -d free"), Ok(Gate::Run));
    assert_eq!(gate("branch -u origin/main"), Ok(Gate::Run));
    assert_eq!(gate("branch -m free renamed"), Ok(Gate::Run));
    assert!(gate("branch -dr origin/main").is_err());
    assert!(gate("branch --remo -d origin/main").is_err());
    assert!(gate("branch -m peer other").is_err());
    assert!(gate("branch --mov peer other").is_err());
    assert!(gate("branch -m other").is_err());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ref_deletes_and_maintenance_stay_inside_the_repo() {
    let here = Path::new("/");
    let gate = |line: &str| gate_with(&strings(line), here, here, &Vec::new).map(|(gate, _)| gate);

    assert_eq!(gate("update-ref -d refs/heads/x"), Ok(Gate::Run));
    assert_eq!(gate("tag -d v1"), Ok(Gate::Run));
    assert_eq!(gate("gc --prune=now"), Ok(Gate::Run));
    assert_eq!(gate("maintenance run --task=gc"), Ok(Gate::Run));
    assert_eq!(gate("sparse-checkout set apps"), Ok(Gate::Run));
    assert!(matches!(gate("submodule update --init"), Ok(Gate::Ask(_))));
    assert!(gate("update-ref -d refs/remotes/origin/main").is_err());
    assert!(gate("update-ref -d HEAD").is_err());
    assert!(gate("update-ref refs/heads/x HEAD").is_err());
    assert!(gate("update-ref -m -d refs/heads/x HEAD").is_err());
    assert!(gate("tag -s v1").is_err());
    assert!(gate("tag -a leak -F /etc/passwd --format -d").is_err());
    assert!(gate("maintenance start").is_err());
    assert!(gate("sparse-checkout set --stdin").is_err());
    assert!(gate("commit -m x").is_err());
}

/// A path from the agent's cwd becomes absolute for the host. A live thread's checkout: never removed or moved.
#[test]
fn worktree_paths_go_absolute_and_live_checkouts_stay() {
    let here = Path::new("/repo/app/sub");
    let live = || vec![PathBuf::from("/repo/live")];
    let gate = |line: &str| gate_with(&strings(line), here, Path::new("/repo/app"), &live);

    let (asked, args) = gate("worktree remove ../../slot").unwrap();

    assert!(matches!(asked, Gate::Ask(why) if why.ends_with("with its ignored files")));
    assert_eq!(args, strings("worktree remove /repo/app/sub/../../slot"));
    assert_eq!(
        gate("worktree prune --expire now"),
        Ok((Gate::Run, strings("worktree prune --expire now")))
    );

    for force in ["--force", "-ff", "--forc"] {
        let asked = gate(&format!("worktree remove {force} /tmp/slot"));

        assert!(
            matches!(asked, Ok((Gate::Ask(why), _)) if why.ends_with("with its changes")),
            "{force}"
        );
    }

    assert!(matches!(gate("worktree move /tmp/a /tmp/b"), Ok((Gate::Ask(_), _))));
    assert!(matches!(gate("worktree repair /tmp/a"), Ok((Gate::Ask(_), _))));
    assert!(gate("worktree remove /repo/live").is_err());
    assert!(gate("worktree move /repo/live /tmp/b").is_err());
    assert!(gate("worktree add /tmp/x").is_err());
}

#[test]
fn a_write_keeps_its_own_keys_and_loses_the_rest() {
    let before = [
        pair("core.hookspath", "/x/codehead-hooks"),
        pair("remote.origin.url", "git@x:o/r.git"),
        pair("branch.old.merge", "refs/heads/old"),
        pair("branch.old.mergeoptions", "--no-ff"),
    ];
    let renamed = [
        pair("core.hookspath", "/x/codehead-hooks"),
        pair("remote.origin.url", "git@x:o/r.git"),
        pair("branch.new.merge", "refs/heads/old"),
        pair("branch.new.mergeoptions", "--no-ff"),
        pair("branch.new.remote", "origin"),
        pair("core.sparsecheckout", "true"),
    ];
    let program = [
        pair("remote.origin.url", "git@x:o/r.git"),
        pair("core.fsmonitor", "sh evil"),
        pair("branch.new.remote", "/home/me/secret"),
    ];

    let kept = beyond(&before, &renamed);
    let lost = beyond(&before, &program);

    assert_eq!(kept, Vec::<String>::new());
    assert_eq!(lost, strings("core.fsmonitor branch.new.remote core.hookspath"));
}

/// The proof on disk: a key outside the call's own is undone, the file as it was.
#[test]
fn a_snapshot_undoes_a_foreign_config_change() {
    let dir = repo("writes-snapshot");
    let root = dir.join("app");
    let config = root.join(".git/config");

    let snapshot = Snapshot::take(&root);

    sh(&root, "git config branch.free.merge refs/heads/free");

    let own = snapshot.keep();
    let before = std::fs::read(&config).unwrap();
    let snapshot = Snapshot::take(&root);

    sh(&root, "git config core.fsmonitor 'sh evil'");

    let foreign = snapshot.keep();

    assert_eq!(own, Ok(()));
    assert!(foreign.is_err_and(|why| why.contains("core.fsmonitor")));
    assert_eq!(std::fs::read(&config).unwrap(), before);

    let _ = std::fs::remove_dir_all(&dir);
}
