use super::*;
use crate::infra::fixture::sh;

/// A repo NAME that tracks `.env.example` and `apps/app/.env.test`, with an untracked `.env`.
fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-env-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(dir.join("apps/app")).expect("dir");
    sh(
        &dir,
        "git init -q && echo x > .env.example && echo x > apps/app/.env.test && git add -A \
         && echo key > .env && echo key > apps/app/.env.local",
    );
    dir
}

/// Tracked `.env*` files stay writable for local CI's `git reset --hard`; `.env` and `.env.local` stay hidden.
#[test]
fn tracked_env_files_stay_visible_in_other_worktrees() {
    let peer = repo("peer");
    let home = std::env::temp_dir().join(format!("codehead-env-home-{}", std::process::id()));

    let mut found = env_files(std::slice::from_ref(&peer), &home);

    found.sort();

    assert_eq!(found, [peer.join(".env"), peer.join("apps/app/.env.local")]);

    let _ = std::fs::remove_dir_all(&peer);
}

/// An agent adds an empty `.env` to the index it writes: the owner's `.env` at that path stays hidden.
#[test]
fn an_index_entry_with_other_content_uncovers_no_env_file() {
    let peer = repo("forged");
    let home = std::env::temp_dir().join(format!("codehead-env-home-{}", std::process::id()));

    sh(
        &peer,
        "git update-index --add --cacheinfo 100644,$(git hash-object -w /dev/null),.env",
    );

    assert!(env_files(std::slice::from_ref(&peer), &home).contains(&peer.join(".env")));

    let _ = std::fs::remove_dir_all(&peer);
}
