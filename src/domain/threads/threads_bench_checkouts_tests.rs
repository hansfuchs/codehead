use super::*;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(dir).output().unwrap();

    assert!(output.status.success(), "git {args:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A bench checkout of thread ID in a new test repo.
fn checkout(name: &str, id: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let repo = std::env::temp_dir().join(format!("ch-bench-sweep-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);

    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(
        &repo,
        &[
            "-c",
            "user.email=t@t",
            "-c",
            "user.name=t",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "1",
        ],
    );

    let dir = crate::engine::data_dir()
        .join("bench")
        .join(format!("sweep-{name}"))
        .join("threads")
        .join(id);
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    git(
        &repo,
        &["worktree", "add", "-q", "--detach", &dir.to_string_lossy(), "HEAD"],
    );

    (repo, dir)
}

/// A checkout of a thread 0 record names: out of the disk and of git's worktree list.
#[test]
fn sweep_drops_checkouts_of_gone_threads() {
    let (repo, dir) = checkout("gone", "6b0gone");

    sweep(vec![("6b0gone".into(), dir.clone())]);

    assert!(!dir.exists());
    assert!(!git(&repo, &["worktree", "list"]).contains("6b0gone"));

    std::fs::remove_dir_all(&repo).unwrap();
}

/// An open thread's checkout used today stays; after a day without a run it goes.
#[test]
fn sweep_keeps_fresh_checkouts_of_open_threads() {
    let base = std::env::temp_dir().join(format!("ch-bench-open-{}", std::process::id()));
    let thread = store::Thread::new("bench sweep", "", &base, Vec::new());

    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    let (repo, dir) = checkout("open", &thread.id);
    let checkouts = || vec![(thread.id.clone(), dir.clone())];

    sweep(checkouts());

    assert!(dir.is_dir());

    let day_ago = std::time::SystemTime::now() - std::time::Duration::from_hours(25);

    std::fs::File::open(&dir).unwrap().set_modified(day_ago).unwrap();
    sweep(checkouts());

    assert!(!dir.exists());

    std::fs::remove_dir_all(&repo).unwrap();
}
