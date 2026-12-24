use super::*;

use crate::infra::fixture::temp_dir;
use crate::infra::sandbox::Policy;

/// A home with a repo (written), keys (hidden), a `.env` and git config in the repo, and a dir outside the roots.
struct Tree {
    home: PathBuf,
    repo: PathBuf,
    other: PathBuf,
    guard: Guard,
}

fn tree(tag: &str) -> Tree {
    let base = temp_dir(tag).canonicalize().expect("temp dir");
    let home = base.join("home");
    let repo = home.join("repo");
    let other = base.join("other");

    for dir in [home.join(".ssh"), repo.join(".git"), other.clone()] {
        std::fs::create_dir_all(dir).expect("dir");
    }

    for file in [repo.join(".env"), repo.join(".git/config"), base.join("empty")] {
        std::fs::write(file, "").expect("file");
    }

    let policy = Policy {
        write: vec![repo.clone()],
        hide: vec![home.join(".ssh"), repo.join(".env")],
        protect: vec![repo.join(".git/config")],
        ..Policy::default()
    };
    let guard = Guard {
        rules: policy.rules(),
        roots: vec![home.clone()],
        empty: base.join("empty"),
        own: None,
    };

    Tree {
        home,
        repo,
        other,
        guard,
    }
}

fn overlay(source: Option<&Path>, target: &str, writable: bool) -> Overlay {
    Overlay {
        source: source.map(Path::to_path_buf),
        target: target.to_string(),
        writable,
    }
}

/// `-v $HOME:/h`: read only as in the sandbox, the repo written, keys and `.env` covered.
#[test]
fn home_bind_gets_the_sandboxs_rules() {
    let tree = tree("docker-home");

    let bind = tree.guard.bind(&tree.home, "/h", true).expect("bind");

    assert_eq!(bind.source, tree.home);
    assert!(!bind.writable);
    assert_eq!(
        bind.overlays,
        vec![
            overlay(None, "/h/.ssh", false),
            overlay(Some(&tree.repo), "/h/repo", true),
            overlay(Some(&tree.guard.empty), "/h/repo/.env", false),
            overlay(Some(&tree.repo.join(".git/config")), "/h/repo/.git/config", false),
        ]
    );
}

/// `-v $HOME:/h:ro`: 0 write anywhere, hidden paths still covered.
#[test]
fn read_only_bind_writes_nowhere() {
    let tree = tree("docker-home-ro");

    let bind = tree.guard.bind(&tree.home, "/h/", false).expect("bind");

    assert!(!bind.writable);
    assert_eq!(
        bind.overlays,
        vec![
            overlay(None, "/h/.ssh", false),
            overlay(Some(&tree.guard.empty), "/h/repo/.env", false),
        ]
    );
}

#[test]
fn repo_bind_writes_with_secrets_covered() {
    let tree = tree("docker-repo");

    let bind = tree.guard.bind(&tree.repo.join("."), "/app", true).expect("bind");

    assert!(bind.writable);
    assert_eq!(bind.source, tree.repo);
    assert_eq!(bind.overlays.len(), 2);
}

#[test]
fn hidden_outside_and_missing_sources_are_refused() {
    let tree = tree("docker-refused");

    let hidden = tree.guard.bind(&tree.home.join(".ssh"), "/k", false);
    let outside = tree.guard.bind(&tree.other, "/o", false);
    let missing = tree.guard.bind(&tree.home.join("0"), "/m", false);
    let root = tree.guard.bind(Path::new("/"), "/host", false);

    assert!(hidden.unwrap_err().contains("hidden"));
    assert!(outside.unwrap_err().contains("outside"));
    assert!(missing.unwrap_err().contains("0 such path"));
    assert!(root.unwrap_err().contains("outside"));
}

#[test]
fn deepest_rule_wins() {
    let tree = tree("docker-access");

    let config = tree.guard.access(&tree.repo.join(".git/config"));
    let source = tree.guard.access(&tree.repo.join("src/main.rs"));
    let key = tree.guard.access(&tree.home.join(".ssh/id_ed25519"));
    let elsewhere = tree.guard.access(Path::new("/etc"));

    assert_eq!(config, Access::Read);
    assert_eq!(source, Access::Write);
    assert_eq!(key, Access::Hidden);
    assert_eq!(elsewhere, Access::Read);
}

/// A container writes what bubblewrap only layers: such a bind is read only on Linux.
#[test]
fn a_layered_cache_is_never_written_by_a_container() {
    let base = temp_dir("docker-layered").canonicalize().expect("temp dir");
    let guard = Guard {
        rules: vec![(Rule::Layered, base.clone())],
        ..Guard::default()
    };

    let bind = guard.bind(&base, "/r", true).expect("bind");

    assert_eq!(bind.writable, !cfg!(target_os = "linux"));
}

/// A source swapped for a link to a hidden dir after `docker create`: 0 start.
#[test]
fn a_swapped_bind_source_stops_the_start() {
    let tree = tree("docker-swap");
    let source = tree.repo.join("data");
    let mounts = serde_json::json!([{ "Type": "bind", "Source": source, "RW": true }]);

    std::fs::create_dir(&source).expect("source");
    let as_made = tree.guard.unmoved(&mounts);

    std::fs::remove_dir(&source).expect("source");
    std::os::unix::fs::symlink(tree.home.join(".ssh"), &source).expect("link");
    let swapped = tree.guard.unmoved(&mounts);

    assert_eq!(as_made, Ok(()));
    assert!(swapped.is_err());
}
