use std::path::PathBuf;

use super::*;
use crate::domain::threads::{archive, git, unarchive};

/// A repo `r` (`kept.txt` committed) in a new dir with a worktree per name, each with `kept.txt`
/// changed and `<name>.txt` untracked.
fn repo_with(test: &str, worktrees: &[&str]) -> PathBuf {
    let base = std::env::temp_dir().join(format!("ch-stashes-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();
    crate::infra::fixture::sh(
        &base,
        "git init -q -b main r && cd r && echo 1 > kept.txt && git add . && git commit -q -m 1",
    );

    for name in worktrees {
        crate::infra::fixture::sh(
            &base.join("r"),
            &format!(
                "git worktree add -q -b {name} ../{name} && echo {name} > ../{name}/kept.txt && echo {name} > ../{name}/{name}.txt"
            ),
        );
    }

    base
}

fn thread_in(base: &Path, worktree: &str) -> store::Thread {
    let mut thread = store::Thread::new(worktree, "task", &base.join("r"), vec!["ada".into()]);

    thread.worktree = Some(base.join(worktree).display().to_string());
    thread.branch = Some(worktree.into());
    thread.save().unwrap();
    thread
}

/// Archive: own and extra files are stashed by commit; the thread's own go back into its new
/// worktree, the extra ones are named, each stash stays its thread's.
#[test]
fn an_archive_remembers_the_stash_of_each_worktree() {
    let base = repo_with("archive", &["one", "two", "extra"]);
    let repo = base.join("r");
    let mut one = thread_in(&base, "one");
    let two = thread_in(&base, "two");

    one.checkouts.push(store::Checkout {
        dir: base.join("extra").display().to_string(),
        branch: None,
    });
    one.save().unwrap();

    let out = archive(&one.id, false).unwrap();

    archive(&two.id, false).unwrap();

    assert!(out.contains("2 uncommitted files → git stash"), "{out}");

    let stashes = store::load(&one.id).unwrap().stashes;
    let owners: Vec<(&str, bool)> = stashes.iter().map(|stash| (stash.branch.as_str(), stash.own)).collect();

    assert_eq!(owners, [("extra", false), ("one", true)]);

    // the branch is back; 0 host starts in a test
    let _ = unarchive(&one.id);
    let again = base.join("again");

    assert!(git(&repo, &["worktree", "add", "-q", &again.display().to_string(), "one"]).0);

    let restored = restore(&stashes, Some(&again));

    assert!(
        restored.stay_lines[0].contains("files of extra are still in git stash"),
        "{restored:?}"
    );
    assert_eq!(restored.stay, stashes[..1]);
    assert!(restored.back[0].starts_with("2 uncommitted files back"), "{restored:?}");
    assert_eq!(std::fs::read_to_string(again.join("kept.txt")).unwrap().trim(), "one");
    assert!(again.join("one.txt").is_file() && !again.join("two.txt").exists());

    for id in [&one.id, &two.id] {
        let _ = store::delete(id);
    }

    let _ = std::fs::remove_dir_all(base);
}

/// The branch name came back with other work (another thread made it): the stash stays, the
/// worktree is clean, the line names the stash.
#[test]
fn a_stash_that_does_not_fit_stays_and_is_named() {
    let base = repo_with("conflict", &["one"]);
    let repo = base.join("r");
    let thread = thread_in(&base, "one");

    archive(&thread.id, false).unwrap();

    let stashes = store::load(&thread.id).unwrap().stashes;
    let again = base.join("again");

    crate::infra::fixture::sh(
        &repo,
        "git worktree add -q -b one ../again && cd ../again && echo other > kept.txt && git commit -q -am 2",
    );

    let restored = restore(&stashes, Some(&again));
    let line = &restored.stay_lines[0];

    assert!(line.contains("git conflict in"), "{line}");
    assert!(
        line.contains(&format!("stash apply {}", &stashes[0].commit[..12])),
        "{line}"
    );
    assert_eq!(restored.stay, stashes);
    assert_eq!(git(&again, &["status", "--porcelain"]).1, "");
    assert_eq!(crate::infra::git_stash::stashes(&repo).unwrap().len(), 1);

    let _ = store::delete(&thread.id);
    let _ = std::fs::remove_dir_all(base);
}

/// The 2nd thread took the branch name the 1st one's archive gave back.
#[test]
fn threads_on_1_branch_name_get_their_own_files() {
    let base = repo_with("same-name", &["one"]);
    let repo = base.join("r");
    let first = thread_in(&base, "one");

    archive(&first.id, false).unwrap();
    crate::infra::fixture::sh(
        &repo,
        "git worktree add -q -b one ../one && echo second > ../one/kept.txt",
    );

    let second = thread_in(&base, "one");

    archive(&second.id, false).unwrap();

    for (thread, text) in [(&first, "one"), (&second, "second")] {
        let again = base.join(text).join("again");
        let stashes = store::load(&thread.id).unwrap().stashes;

        assert!(
            git(
                &repo,
                &["worktree", "add", "-q", "--detach", &again.display().to_string()]
            )
            .0
        );
        assert_eq!(restore(&stashes, Some(&again)).back.len(), 1);
        assert_eq!(std::fs::read_to_string(again.join("kept.txt")).unwrap().trim(), text);

        let _ = store::delete(&thread.id);
    }

    let _ = std::fs::remove_dir_all(base);
}

/// A thread without a worktree to come says where the files are, until the owner drops them.
#[test]
fn an_unarchive_names_the_files_that_do_not_come_back() {
    let base = repo_with("named", &["one", "extra"]);
    let mut thread = thread_in(&base, "one");

    thread.worktree = None;
    thread.branch = None;
    thread.checkouts.push(store::Checkout {
        dir: base.join("extra").display().to_string(),
        branch: None,
    });
    thread.save().unwrap();
    archive(&thread.id, false).unwrap();

    let said = unarchive(&thread.id).unwrap();

    assert!(
        said.contains("files of extra are still in git stash") && said.contains("stash apply"),
        "{said}"
    );

    crate::infra::fixture::sh(&base.join("r"), "git stash drop -q");

    assert_eq!(unarchive(&thread.id).unwrap(), "unarchived");

    let _ = store::delete(&thread.id);
    let _ = std::fs::remove_dir_all(base);
}

/// git does not list the stashes: that is not a stash the owner dropped.
#[test]
fn a_stash_git_cannot_list_stays_in_the_record() {
    let base = repo_with("unlisted", &["one"]);
    let repo = base.join("r");
    let thread = thread_in(&base, "one");

    archive(&thread.id, false).unwrap();

    let stashes = store::load(&thread.id).unwrap().stashes;

    std::fs::write(repo.join(".git/HEAD"), "broken").unwrap();

    let restored = restore(&stashes, None);

    assert_eq!(restored.stay, stashes);
    assert_eq!((restored.stay.len(), restored.stay_lines.len()), (1, 1));

    let _ = store::delete(&thread.id);
    let _ = std::fs::remove_dir_all(base);
}
