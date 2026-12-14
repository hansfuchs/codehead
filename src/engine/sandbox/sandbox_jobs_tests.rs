use super::*;

fn job() -> Job {
    Job {
        backend: Backend::Bwrap("/usr/bin/bwrap".into()),
        network: Network::On,
        walls: Walls::default(),
        git_config: Vec::new(),
    }
}

fn repo(name: &str) -> PathBuf {
    let dir = crate::infra::fixture::temp_dir(name);

    crate::infra::fixture::sh(&dir, "git init -q");
    dir.canonicalize().unwrap()
}

/// The checks write the checkout, never its git.
#[test]
fn checks_write_the_checkout_and_keep_its_git_read_only() {
    let dir = repo("jobs-checks");

    let (_, policy) = read_only(job(), &dir, std::slice::from_ref(&dir), Vec::new());

    assert!(policy.write.contains(&dir));
    assert!(policy.protect.contains(&dir.join(".git")));
    assert!(
        policy.hide.iter().any(|path| path.ends_with(".ssh")),
        "{:?}",
        policy.hide
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The hooks write the checkout and its git dir (the index), never its config, hooks or refs.
#[test]
fn hooks_write_the_index_but_never_config_hooks_or_refs() {
    let dir = repo("jobs-hooks");
    let git = dir.join(".git");

    let (_, policy) = hooks(job(), &dir);

    assert!(
        policy.write.contains(&dir) && policy.write.contains(&git),
        "{:?}",
        policy.write
    );
    assert!(!policy.protect.contains(&git));

    for guarded in ["config", "hooks", "HEAD", "refs", "packed-refs"] {
        assert!(
            policy.protect.contains(&git.join(guarded)),
            "{guarded}: {:?}",
            policy.protect
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// The setup reads what `setup_read` names (relative to the main checkout), the hooks' rest.
#[test]
fn setup_reads_its_named_files_and_nothing_hidden_else() {
    let dir = repo("jobs-setup");
    let root = crate::infra::fixture::temp_dir("jobs-setup-root");

    let (_, policy) = setup(job(), &dir, &root, &[".env".to_string()]);

    assert!(policy.read.contains(&root.join(".env")));
    assert!(policy.protect.contains(&dir.join(".git/hooks")));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&root);
}

/// LINE via `sh -c` in DIR, in POLICY on this machine's OS sandbox: did it exit 0. None: 0
/// sandbox that starts here (the skip names why).
fn run_in(policy: &Policy, dir: &Path, line: &str) -> Option<bool> {
    let backend = match crate::infra::sandbox::backend() {
        Ok(backend) => backend,
        Err(why) => {
            crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
            return None;
        }
    };

    let exe = crate::engine::build::agent_exe();
    let mut command = crate::infra::sandbox::command(&backend, policy, "sh", dir, &exe);
    let output = command.arg("-c").arg(line).current_dir(dir).output().ok()?;

    // the sandbox there but unable to start (a sandbox around this test run): 0 proof here
    let stderr = String::from_utf8_lossy(&output.stderr);

    if stderr.contains("bwrap:") || stderr.contains("sandbox_apply:") {
        crate::infra::sandbox::skip_unsandboxed(&format!(
            "the sandbox does not start here: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
        return None;
    }

    Some(output.status.success())
}

/// The proof of `for_setup`: a setup writes the checkout, never the hooks or config of its git.
#[test]
fn a_sandboxed_setup_writes_the_checkout_but_never_its_git_hooks_or_config() {
    let dir = repo("jobs-setup-run");
    let root = crate::infra::fixture::temp_dir("jobs-setup-run-root");
    let (_, policy) = setup(job(), &dir, &root, &[]);

    let wrote = run_in(&policy, &dir, "echo built > out");
    let hooked = run_in(&policy, &dir, "echo evil > .git/hooks/pre-commit");
    let configured = run_in(&policy, &dir, "echo evil >> .git/config");

    if wrote.is_some() {
        assert_eq!((wrote, hooked, configured), (Some(true), Some(false), Some(false)));
        assert!(!dir.join(".git/hooks/pre-commit").exists());
    }

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&root);
}

/// The proof of `for_hooks`: a commit hook writes the index, never HEAD or a ref.
#[test]
fn a_sandboxed_commit_hook_writes_the_index_but_never_head_or_refs() {
    let dir = repo("jobs-hooks-run");
    let (_, policy) = hooks(job(), &dir);

    let staged = run_in(&policy, &dir, "echo x > file && git add file");
    let moved = run_in(&policy, &dir, "echo ref: refs/heads/evil > .git/HEAD");
    let tagged = run_in(&policy, &dir, "mkdir -p .git/refs/tags && echo 0 > .git/refs/tags/evil");

    if staged.is_some() {
        assert_eq!((staged, moved, tagged), (Some(true), Some(false), Some(false)));
        assert!(!dir.join(".git/refs/tags/evil").exists());
    }

    let _ = std::fs::remove_dir_all(&dir);
}

/// A job of a thread of a space: another space's folder hidden, the space's git identity set.
#[test]
fn a_job_of_a_space_keeps_its_walls_and_identity() {
    let dir = repo("jobs-walls");
    let other = crate::infra::fixture::temp_dir("jobs-walls-other");
    let walled = Job {
        walls: Walls {
            hide: vec![other.clone()],
            ..Walls::default()
        },
        git_config: vec![("user.email".to_string(), "ada@acme.dev".to_string())],
        ..job()
    };

    let (_, policy) = read_only(walled, &dir, std::slice::from_ref(&dir), Vec::new());
    let (_, open) = read_only(job(), &dir, std::slice::from_ref(&dir), Vec::new());

    assert!(policy.hide.contains(&other));
    assert!(policy.write.contains(&dir));
    assert!(
        policy
            .git_config
            .contains(&("user.email".to_string(), "ada@acme.dev".to_string()))
    );
    assert!(!open.hide.contains(&other));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&other);
}
