use super::*;

fn host(line: &str) -> bool {
    let command: Vec<OsString> = line.split_whitespace().map(OsString::from).collect();

    host_write(&command)
}

#[test]
fn branch_writes_go_to_the_host_listings_and_new_branches_stay() {
    for line in [
        "branch -d old",
        "branch -Df old",
        "branch --delete old",
        "branch -m old new",
        "branch -u origin/main",
        "branch --set-upstream-to=origin/main",
        "branch --track=direct x origin/x",
        "branch --unset-upstream",
    ] {
        assert!(host(line), "{line}");
    }

    for line in [
        "branch",
        "branch -vv",
        "branch -a --sort=-committerdate",
        "branch --list feat-*",
        "branch new",
        "branch --no-track new origin/x",
    ] {
        assert!(!host(line), "{line}");
    }
}

#[test]
fn ref_deletes_maintenance_and_peer_worktrees_go_to_the_host() {
    for line in [
        "tag -d v1",
        "update-ref -d refs/heads/x",
        "gc --prune=now",
        "pack-refs --all",
        "maintenance run",
        "worktree remove ../x",
        "worktree prune",
        "sparse-checkout set apps",
        "submodule update --init",
    ] {
        assert!(host(line), "{line}");
    }

    for line in [
        "tag v1",
        "tag -l",
        "update-ref refs/heads/x HEAD",
        "worktree add ../x",
        "worktree list",
        "sparse-checkout list",
        "submodule",
        "submodule status",
        "status",
    ] {
        assert!(!host(line), "{line}");
    }
}
