use super::*;

fn strings(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| (*word).to_string()).collect()
}

#[test]
fn git_runs_only_remote_calls_to_a_configured_remote() {
    let remotes = strings(&["origin"]);

    assert!(check_git(&strings(&["push", "-u", "origin", "HEAD"]), &remotes).is_ok());
    assert!(check_git(&strings(&["fetch"]), &remotes).is_ok());
    assert!(check_git(&strings(&["commit", "-m", "x"]), &remotes).is_err());
    assert!(check_git(&strings(&["fetch", "/home/me/other-repo"]), &remotes).is_err());
    assert!(check_git(&strings(&["fetch", "--upload-pack=sh -c id", "origin"]), &remotes).is_err());
    assert!(check_git(&strings(&["push", "--receive-pack", "x", "origin"]), &remotes).is_err());
    assert!(check_git(&strings(&["ls-remote", "-u", "x", "origin"]), &remotes).is_err());
    assert!(check_git(&strings(&["-c", "core.sshCommand=x", "push"]), &remotes).is_err());
}

#[test]
fn gh_runs_pr_calls_and_api_reads_only() {
    assert!(check_gh(&strings(&["pr", "create", "--fill"])).is_ok());
    assert!(check_gh(&strings(&["api", "repos/o/r/pulls"])).is_ok());
    assert!(check_gh(&strings(&["api", "-X", "DELETE", "repos/o/r"])).is_err());
    assert!(check_gh(&strings(&["api", "repos/o/r/issues", "-f", "title=x"])).is_err());
    assert!(check_gh(&strings(&["api", "--method=POST", "x"])).is_err());
    assert!(check_gh(&strings(&["auth", "token"])).is_err());
    assert!(check_gh(&strings(&["secret", "list"])).is_err());
}

#[test]
fn a_call_must_run_in_a_checkout_of_the_thread() {
    let base = std::env::temp_dir().join(format!("codehead-remote-{}", std::process::id()));
    let checkout = base.join("wt");
    let other = base.join("other");

    std::fs::create_dir_all(checkout.join("src")).unwrap();
    std::fs::create_dir_all(&other).unwrap();

    let remotes = |_: &Path| vec!["origin".to_string()];
    let request = |cwd: &Path| json!({"tool": "git", "args": ["push"], "cwd": cwd, "agent": "ada"});

    let inside = check(
        &request(&checkout.join("src")),
        std::slice::from_ref(&checkout),
        &remotes,
    );
    let outside = check(&request(&other), std::slice::from_ref(&checkout), &remotes);
    let tool = check(
        &json!({"tool": "curl", "args": [], "cwd": checkout}),
        std::slice::from_ref(&checkout),
        &remotes,
    );

    assert_eq!(inside.map(|call| call.agent), Ok("ada".to_string()));
    assert!(outside.unwrap_err().contains("not a checkout of this thread"));
    assert!(tool.is_err());
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .env_remove(crate::infra::sandbox::MARK)
        .current_dir(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();

    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[test]
fn the_host_pushes_for_a_sandboxed_agent_without_its_hooks() {
    let base = std::env::temp_dir().join(format!("codehead-remote-push-{}", std::process::id()));
    let origin = base.join("origin.git");
    let work = base.join("work");

    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&work).unwrap();
    git(&base, &["init", "-q", "--bare", "origin.git"]);
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["remote", "add", "origin", origin.to_str().unwrap()]);
    git(&work, &["commit", "-q", "--allow-empty", "-m", "c1"]);

    // a hook the agent wrote: it must not run outside the sandbox
    std::fs::write(
        work.join(".git/hooks/pre-push"),
        "#!/bin/sh\ntouch \"$0.ran\"\nexit 1\n",
    )
    .unwrap();
    Command::new("chmod")
        .arg("755")
        .arg(work.join(".git/hooks/pre-push"))
        .status()
        .unwrap();

    let thread = crate::engine::store::Thread::new("t", "", &work, vec!["ada".into()]);

    thread.save().unwrap();
    let request =
        json!({"op": "remote", "tool": "git", "args": ["push", "origin", "main"], "cwd": work, "agent": "ada"});

    let reply = run(&thread.id, &request, &|_, _| false);

    assert_eq!(reply["code"], 0, "{reply}");
    assert_eq!(git(&origin, &["rev-parse", "main"]), git(&work, &["rev-parse", "HEAD"]));
    assert!(!work.join(".git/hooks/pre-push.ran").exists());

    let _ = std::fs::remove_dir_all(&base);
}
