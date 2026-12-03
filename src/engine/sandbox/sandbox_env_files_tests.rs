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

/// A worktree's tracked `.env*` files stay writable (local CI's `git reset --hard`); its own
/// `.env`, `.env.local` stay hidden.
#[test]
fn tracked_env_files_stay_visible_in_other_worktrees() {
    let own = repo("own");
    let peer = repo("peer");
    let home = std::env::temp_dir().join(format!("codehead-env-home-{}", std::process::id()));

    let mut found = env_files(std::slice::from_ref(&peer), &home, std::slice::from_ref(&own));

    found.sort();

    assert_eq!(found, [peer.join(".env"), peer.join("apps/app/.env.local")]);

    let _ = std::fs::remove_dir_all(&own);
    let _ = std::fs::remove_dir_all(&peer);
}
