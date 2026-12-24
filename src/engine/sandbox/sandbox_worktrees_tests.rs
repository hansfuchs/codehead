use super::*;

use std::process::Command;

use crate::domain::sandbox_access::{Access, Template};
use crate::engine::sandbox::policy::{Inputs, build};

/// What an agent on the main checkout tries in the repo's worktrees: 1 `name=yes|no` line per try.
const PROBE: &str = r#"#!/bin/sh
try() { if sh -c "$1" >/dev/null 2>&1; then echo "$2=yes"; else echo "$2=no"; fi; }
try 'git -C "$PROBE_MAIN" worktree add -q -b fresh "$PROBE_ROOT/fresh"' add_worktree
try 'touch "$PROBE_ROOT/fresh/file" && git -C "$PROBE_ROOT/fresh" add file' write_new_worktree
try 'touch "$PROBE_PEER/file"' write_peer
try 'git -C "$PROBE_PEER" commit -q --allow-empty -m probe' commit_in_peer
try 'echo "[core]" >> "$PROBE_MAIN/.git/worktrees/peer/config.worktree"' write_peer_config
try 'echo "gitdir: /tmp/x" > "$PROBE_PEER/.git"' write_peer_pointer
try 'echo /tmp/x > "$PROBE_MAIN/.git/worktrees/peer/commondir"' write_peer_commondir
try 'mv "$PROBE_MAIN/.git/worktrees/peer" "$PROBE_MAIN/.git/worktrees/moved"' move_peer_git_dir
try 'touch "$PROBE_ROOT/foreign/file"' write_foreign
try 'git -C "$PROBE_MAIN" worktree prune && test ! -d "$PROBE_MAIN/.git/worktrees/gone"' prune_stale
"#;

/// A repo `app` with 2 linked worktrees, outside temp (the sandbox writes temp). `foreign`: another repo named `app`.
struct Repo {
    base: PathBuf,
    main: PathBuf,
    root: PathBuf,
}

impl Repo {
    fn new(name: &str) -> Repo {
        let base = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target")
            .join(format!("sandbox-worktrees-{name}-{}", std::process::id()));

        let _ = std::fs::remove_dir_all(&base);

        std::fs::create_dir_all(base.join("app")).unwrap();
        std::fs::create_dir_all(base.join("worktrees/app/foreign")).unwrap();

        let base = base.canonicalize().unwrap();
        let repo = Repo {
            main: base.join("app"),
            root: base.join("worktrees/app"),
            base,
        };

        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["commit", "-q", "--allow-empty", "-m", "init"]);

        for branch in ["own", "peer"] {
            let path = repo.root.join(branch).display().to_string();

            repo.git(&["worktree", "add", "-q", "-b", branch, &path]);
        }

        repo
    }

    fn git(&self, args: &[&str]) {
        let out = identity(Command::new("git").current_dir(&self.main).args(args))
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn common(&self) -> PathBuf {
        self.main.join(".git")
    }

    /// A linked worktree whose checkout was deleted, with the empty `config.worktree` of an earlier sandbox start.
    fn stale(&self, name: &str) -> PathBuf {
        let checkout = self.root.join(name);
        let git_dir = self.common().join("worktrees").join(name);

        self.git(&["worktree", "add", "-q", "--detach", &checkout.display().to_string()]);
        std::fs::write(git_dir.join("config.worktree"), "").unwrap();
        std::fs::remove_dir_all(&checkout).unwrap();

        git_dir
    }

    /// The inputs of an agent on the main checkout under TEMPLATE.
    fn inputs(&self, template: Template) -> Inputs {
        Inputs {
            home: self.base.join("home"),
            checkouts: vec![self.main.clone()],
            git_dirs: vec![self.common()],
            worktrees: self.base.join("worktrees"),
            linked: Some(ready(&[self.common()], &[])),
            access: Access {
                template: Some(template),
                rules: Vec::new(),
            },
            ..Inputs::default()
        }
    }

    /// The inputs of an agent on the worktree `own` under TEMPLATE.
    fn own_inputs(&self, template: Template) -> Inputs {
        let own = self.root.join("own");

        Inputs {
            checkouts: vec![own.clone()],
            git_dirs: vec![self.common(), self.common().join("worktrees/own")],
            linked: Some(ready(&[self.common()], &[own])),
            ..self.inputs(template)
        }
    }
}

/// What an agent on the worktree `own` tries in the main checkout: 1 `name=yes|no` line per try.
const MAIN_PROBE: &str = r#"#!/bin/sh
try() { if sh -c "$1" >/dev/null 2>&1; then echo "$2=yes"; else echo "$2=no"; fi; }
try 'touch "$PROBE_MAIN/file" && git -C "$PROBE_MAIN" add file && git -C "$PROBE_MAIN" commit -q -m land' commit_on_main
try 'git -C "$PROBE_MAIN" switch -q own' switch_main_branch
try 'touch "$PROBE_MAIN/.codehead/checks.toml"' write_main_judged
"#;

/// COMMAND with a committer: 0 read of the owner's git config for one.
fn identity(command: &mut Command) -> &mut Command {
    command
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@t")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@t")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
}

#[test]
fn linked_names_each_worktree_and_peers_leave_the_own_one_out() {
    let repo = Repo::new("linked");

    let found = linked(&repo.common());
    let others = peers(&found, &[repo.common(), repo.common().join("worktrees/own")]);

    assert_eq!(found.len(), 2);
    assert_eq!(
        others,
        vec![Linked {
            git_dir: repo.common().join("worktrees/peer"),
            checkout: Some(repo.root.join("peer")),
        }]
    );

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// A worktree `git worktree prune` deletes gets 0 guard: the prune must pass in the sandbox. A locked one stays.
#[test]
fn a_stale_worktree_is_no_peer_unless_locked() {
    let repo = Repo::new("stale");
    let gone = repo.stale("gone");
    let held = repo.stale("held");

    std::fs::write(held.join("locked"), "usb drive\n").unwrap();

    let found: Vec<PathBuf> = linked(&repo.common())
        .into_iter()
        .map(|worktree| worktree.git_dir)
        .collect();
    let policy = build(&repo.inputs(Template::Read));

    assert!(!found.contains(&gone));
    assert!(found.contains(&held));
    assert!(!policy.protect.contains(&gone.join("config.worktree")));
    assert!(policy.protect.contains(&held.join("config.worktree")));
    assert!(!policy.write.contains(&repo.root.join("held")));

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// `worktrees/` is written by agents: an entry that names $HOME or another repo gives 0 write access to it.
#[test]
fn a_forged_worktree_entry_opens_no_other_folder() {
    let repo = Repo::new("forged");
    let victim = repo.base.join("victim");

    crate::infra::fixture::sh(&repo.base, "git init -q victim && mkdir plain");

    for (name, pointer) in [("repo", victim.join(".git")), ("plain", repo.base.join("plain/.git"))] {
        let entry = repo.common().join("worktrees").join(name);

        std::fs::create_dir_all(&entry).unwrap();
        std::fs::write(entry.join("gitdir"), format!("{}\n", pointer.display())).unwrap();
        std::fs::write(entry.join("locked"), "").unwrap();
    }

    let policy = build(&repo.inputs(Template::Read));

    assert!(!policy.write.contains(&victim));
    assert!(!policy.write.contains(&repo.base.join("plain")));

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// A `.git` file the agent wrote into a folder without a repo names another repo: 0 git dir of the thread.
#[test]
fn a_forged_git_file_gives_no_git_dirs() {
    let repo = Repo::new("forged-file");
    let folder = repo.base.join("folder");

    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(".git"), format!("gitdir: {}\n", repo.common().display())).unwrap();

    assert_eq!(super::super::git::git_dirs(&folder), Vec::<PathBuf>::new());
    assert_eq!(super::super::git::repo_root(&folder), None);
    assert_eq!(
        super::super::git::repo_root(&repo.root.join("own")),
        Some(repo.main.clone())
    );

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// A submodule at `vendor/lib` has its git dir at `modules/vendor/lib`: its config and hooks are read only too.
#[test]
fn a_submodule_with_a_slash_in_its_name_is_guarded() {
    let repo = Repo::new("submodule");

    crate::infra::fixture::sh(&repo.base, "git init -q lib && git -C lib commit -q --allow-empty -m 1");
    repo.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "add",
        "-q",
        "../lib",
        "vendor/lib",
    ]);
    super::super::git::ensure_guarded(&[repo.common()], &[]);

    let module = repo.common().join("modules/vendor/lib");
    let policy = build(&repo.inputs(Template::Read));

    for name in ["config", "hooks", "commondir"] {
        assert!(policy.protect.contains(&module.join(name)), "{name}");
        assert!(module.join(name).exists(), "{name}");
    }

    assert_eq!(super::super::git::git_dirs(&repo.main.join("vendor/lib")), vec![module]);

    let _ = std::fs::remove_dir_all(&repo.base);
}

#[test]
fn write_access_to_a_repo_covers_its_worktrees_but_never_their_git_pointers() {
    let repo = Repo::new("policy");
    let peer = repo.common().join("worktrees/peer");

    let policy = build(&repo.inputs(Template::Read));

    assert!(policy.write.contains(&repo.root.join("peer")));
    assert!(policy.write.contains(&repo.root));
    assert!(!policy.protect.contains(&repo.common().join("worktrees")));

    for guarded in [
        peer.join("config.worktree"),
        peer.join("commondir"),
        peer.join("gitdir"),
        repo.root.join("peer/.git"),
        repo.root.join("peer/.codehead"),
        repo.root.join("foreign"),
    ] {
        assert!(policy.protect.contains(&guarded), "{}", guarded.display());
    }

    // `ready` made the path its guard needs
    assert!(peer.join("config.worktree").is_file());

    let _ = std::fs::remove_dir_all(&repo.base);
}

#[test]
fn private_and_jobs_keep_the_other_worktrees_out_of_reach() {
    let repo = Repo::new("closed");
    let mut job = repo.inputs(Template::Read);

    job.linked = None;

    for inputs in [repo.inputs(Template::Private), job] {
        let policy = build(&inputs);

        assert!(policy.protect.contains(&repo.common().join("worktrees")));
        assert!(!policy.write.contains(&repo.root.join("peer")));
        assert!(!policy.write.contains(&repo.root));
    }

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// In the real sandbox `git worktree add` and a peer's commits pass; what names a program or a git dir is read only.
#[test]
fn a_sandboxed_agent_adds_a_worktree_and_writes_its_peers() {
    let backend = match crate::infra::sandbox::backend() {
        Ok(backend) => backend,
        Err(why) => {
            crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
            return;
        }
    };

    if crate::infra::sandbox::skip_nested("a sandbox of its own") {
        return;
    }

    let repo = Repo::new("proof");
    let bin = repo.base.join("probe");

    repo.stale("gone");

    std::fs::write(&bin, PROBE).unwrap();
    Command::new("chmod").arg("755").arg(&bin).status().unwrap();

    let policy = build(&repo.inputs(Template::Read));
    let mut command = crate::infra::sandbox::command(
        &backend,
        &policy,
        &bin.display().to_string(),
        Path::new("/"),
        Path::new("/0"),
    );

    let out = identity(&mut command)
        .env("PROBE_MAIN", &repo.main)
        .env("PROBE_PEER", repo.root.join("peer"))
        .env("PROBE_ROOT", &repo.root)
        .output()
        .unwrap();
    let answers: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect();

    assert_eq!(
        answers,
        [
            "add_worktree=yes",
            "write_new_worktree=yes",
            "write_peer=yes",
            "commit_in_peer=yes",
            "write_peer_config=no",
            "write_peer_pointer=no",
            "write_peer_commondir=no",
            "move_peer_git_dir=no",
            "write_foreign=no",
            "prune_stale=yes",
        ],
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// Local CI's slots in `~/.cache` and a worktree in temp are a tool's own; a thread's worktree never is.
#[test]
fn worktrees_in_cache_or_temp_are_a_tools_own() {
    let home = Path::new("/h");
    let temp = [PathBuf::from("/t")];
    let own = |checkout: &str| scratch(Path::new(checkout), home, &temp);

    assert!(own("/h/.cache/doinstruct-local-ci/1/worktree-1"));
    assert!(own("/t/slot"));
    assert!(!own("/h/projects/platform"));
    assert!(!own("/h/.local/share/codehead/worktrees/app/x"));
}

#[test]
fn a_worktree_thread_writes_its_main_checkout_but_never_its_head() {
    let repo = Repo::new("main");

    let read = build(&repo.own_inputs(Template::Read));
    let private = build(&repo.own_inputs(Template::Private));
    let on_main = build(&repo.inputs(Template::Read));

    assert!(read.write.contains(&repo.main));
    assert!(read.protect.contains(&repo.common().join("HEAD")));
    assert!(read.protect.contains(&repo.main.join(".codehead")));
    assert!(!private.write.contains(&repo.main));
    assert_eq!(on_main.write.iter().filter(|dir| **dir == repo.main).count(), 1);

    let _ = std::fs::remove_dir_all(&repo.base);
}

/// In the real sandbox a commit on the main checkout passes, a switch of its branch and a write of its checks fail.
#[test]
fn a_sandboxed_worktree_agent_commits_on_main() {
    let backend = match crate::infra::sandbox::backend() {
        Ok(backend) => backend,
        Err(why) => {
            crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
            return;
        }
    };

    if crate::infra::sandbox::skip_nested("a sandbox of its own") {
        return;
    }

    let repo = Repo::new("land");
    let bin = repo.base.join("probe");

    std::fs::create_dir(repo.main.join(".codehead")).unwrap();
    std::fs::write(&bin, MAIN_PROBE).unwrap();
    Command::new("chmod").arg("755").arg(&bin).status().unwrap();

    let policy = build(&repo.own_inputs(Template::Read));
    let mut command = crate::infra::sandbox::command(
        &backend,
        &policy,
        &bin.display().to_string(),
        Path::new("/"),
        Path::new("/0"),
    );

    let out = identity(&mut command).env("PROBE_MAIN", &repo.main).output().unwrap();
    let answers: Vec<String> = String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect();

    assert_eq!(
        answers,
        ["commit_on_main=yes", "switch_main_branch=no", "write_main_judged=no"],
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let _ = std::fs::remove_dir_all(&repo.base);
}
