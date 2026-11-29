use std::process::Command;

use super::{has, image_tag, key_of, record};

#[test]
fn a_snapshot_key_names_the_repo_and_its_base_commit() {
    let dir = std::env::temp_dir().join(format!("codehead-snapshot-key-{}", std::process::id()));

    let git = |args: &[&str]| {
        let out = Command::new(crate::infra::pushlock::git_bin())
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .unwrap();

        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "-m", "base"]);
    let head = git(&["rev-parse", "HEAD"]);

    let key = key_of(&dir).unwrap();

    assert!(key.ends_with(&head[..12]), "{key}");
    assert!(crate::infra::sandbox::valid_name(&key));
    assert_eq!(image_tag("k"), "codehead-setup:k");
}

#[test]
fn the_registry_remembers_the_snapshots_per_provider() {
    record("provider:e2b", "repo-1");
    record("provider:e2b", "repo-1");

    assert!(has("provider:e2b", "repo-1"));
    assert!(!has("provider:modal", "repo-1"));
}
