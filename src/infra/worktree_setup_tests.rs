use super::*;
use crate::infra::fixture::sh;

fn repo(name: &str) -> PathBuf {
    let repo_dir = std::env::temp_dir().join(format!("codehead-setup-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo_dir);

    std::fs::create_dir_all(&repo_dir).unwrap();
    sh(
        &repo_dir,
        "git init -q && git config user.email t@t && git config user.name t && printf '.env*\\ncerts/\\n' > .gitignore && echo x > a.rs && git add -A && git commit -qm init",
    );
    repo_dir
}

#[test]
fn default_includes_are_the_ignored_env_files() {
    let repo_dir = repo("inc");

    sh(
        &repo_dir,
        "echo S=1 > .env && echo L=1 > .env.local && echo t > .envrc.tracked && git add -f .envrc.tracked && git commit -qm t \
         && mkdir -p apps/web/node_modules/x && echo W=1 > apps/web/.env && echo D=1 > apps/web/node_modules/x/.env \
         && echo node_modules >> .gitignore",
    );

    assert_eq!(includes(&repo_dir), [".env", ".env.local", "apps/web/.env"]);

    std::fs::write(repo_dir.join(".worktreeinclude"), "# local\n.env\ncerts/\n\n").unwrap();

    assert_eq!(includes(&repo_dir), [".env", "certs"]);

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn copy_includes_brings_ignored_files_and_dirs_into_the_worktree() {
    let repo_dir = repo("copy");

    sh(
        &repo_dir,
        "echo S=1 > .env && mkdir -p certs/a && echo k > certs/a/key.pem && printf '.env\\ncerts\\nmissing\\n' > .worktreeinclude",
    );
    let checkout = repo_dir.join("wt");

    sh(&repo_dir, "git worktree add -q -b t wt");
    let copied = copy_includes(&repo_dir, &checkout);

    assert_eq!(copied, [".env", "certs"]);
    assert_eq!(std::fs::read_to_string(checkout.join(".env")).unwrap(), "S=1\n");
    assert!(checkout.join("certs/a/key.pem").is_file());

    // a 2nd run: 0 copies over existing files
    std::fs::write(checkout.join(".env"), "S=2\n").unwrap();

    assert_eq!(copy_includes(&repo_dir, &checkout), [] as [std::string::String; 0]);
    assert_eq!(std::fs::read_to_string(checkout.join(".env")).unwrap(), "S=2\n");

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn scripts_in_order_and_their_env() {
    let repo_dir = repo("script");

    assert!(script(&repo_dir, "setup").is_none());

    std::fs::write(
        repo_dir.join("conductor.json"),
        r#"{"scripts": {"setup": "echo conductor $CONDUCTOR_PORT", "archive": "echo bye"}}"#,
    )
    .unwrap();

    assert_eq!(script(&repo_dir, "setup").unwrap().1, "conductor.json scripts.setup");
    assert_eq!(
        script(&repo_dir, "teardown").unwrap().1,
        "conductor.json scripts.archive"
    );

    std::fs::create_dir_all(repo_dir.join(".codehead")).unwrap();
    std::fs::write(
        repo_dir.join(".codehead/setup"),
        "echo port=$CODEHEAD_PORT root=$CODEHEAD_ROOT name=$CONDUCTOR_WORKSPACE_NAME path=$CONDUCTOR_WORKSPACE_PATH\nexit 3\n",
    )
    .unwrap();
    let (argv, label, _) = script(&repo_dir, "setup").unwrap();

    assert_eq!(label, ".codehead/setup");

    let (ok, out) = run(
        &argv,
        &repo_dir,
        &env(Path::new("/r"), &repo_dir, "t1", "b", Some(40010)),
        (Duration::from_secs(10), &|program| Command::new(program)),
    );

    assert!(!ok, "exit 3: failed");
    assert_eq!(
        out.trim(),
        format!(
            "port=40010 root=/r name={} path={}",
            repo_dir.file_name().unwrap().display(),
            repo_dir.display()
        )
    );

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn a_script_over_its_time_gets_killed() {
    let repo_dir = repo("slow");
    let (ok, out) = run(
        &["sh".into(), "-c".into(), "echo start; sleep 30".into()],
        &repo_dir,
        &[],
        (Duration::from_secs(2), &|program| Command::new(program)),
    );

    assert!(!ok && out.contains("start") && out.contains("stopped after"), "{out}");

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn free_port_skips_held_blocks() {
    let thread = |port: Option<u16>| crate::engine::store::Thread {
        port,
        state: "open".into(),
        ..Default::default()
    };

    assert_eq!(free_port(&[]), 40000);
    assert_eq!(
        free_port(&[thread(Some(40000)), thread(Some(40020)), thread(None)]),
        40010
    );
}

/// The new tab's line of a repo: its copied files, its setup script, the ports.
#[test]
fn the_recipe_names_the_copied_files_and_the_setup_script() {
    let repo = std::env::temp_dir().join(format!("codehead-recipe-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&repo);

    std::fs::create_dir_all(repo.join(".codehead")).unwrap();
    std::fs::write(repo.join(".worktreeinclude"), ".env\n# a comment\nconfig/local.toml\n").unwrap();
    std::fs::write(repo.join(".codehead/setup"), "pnpm install\n").unwrap();

    let line = recipe_now(&repo);

    assert_eq!(line, "copies .env, config/local.toml · runs .codehead/setup · 10 ports");

    let _ = std::fs::remove_dir_all(&repo);
}

/// A teardown the agent wrote into the worktree never runs, only the committed one.
#[test]
fn a_teardown_comes_from_the_committed_main_checkout() {
    let repo_dir = repo("committed");

    assert!(committed_script(&repo_dir, "HEAD", "teardown").is_none());

    std::fs::create_dir_all(repo_dir.join(".codehead")).unwrap();
    std::fs::write(repo_dir.join(".codehead/teardown"), "echo committed\n").unwrap();
    sh(&repo_dir, "git add -A && git commit -qm teardown");
    std::fs::write(repo_dir.join(".codehead/teardown"), "echo agent\n").unwrap();

    let (argv, label, _) = committed_script(&repo_dir, "HEAD", "teardown").unwrap();

    assert_eq!(label, ".codehead/teardown");
    assert_eq!(argv[2], "echo committed\n");

    let _ = std::fs::remove_dir_all(&repo_dir);
}

/// A sandboxed setup copied a hidden `.env` as an empty file: the main checkout's comes back.
#[test]
fn an_include_the_setup_emptied_comes_back() {
    let repo = crate::infra::fixture::temp_dir("restore-repo");
    let worktree = crate::infra::fixture::temp_dir("restore-worktree");

    std::fs::write(repo.join(".worktreeinclude"), ".env\nconfig.json\n").unwrap();
    std::fs::write(repo.join(".env"), "KEY=1\n").unwrap();
    std::fs::write(repo.join("config.json"), "{}").unwrap();
    std::fs::write(worktree.join(".env"), "").unwrap();
    std::fs::write(worktree.join("config.json"), "{\"own\": 1}").unwrap();

    let restored = restore_emptied(&repo, &worktree);

    assert_eq!(restored, vec![".env".to_string()]);
    assert_eq!(std::fs::read_to_string(worktree.join(".env")).unwrap(), "KEY=1\n");
    assert_eq!(
        std::fs::read_to_string(worktree.join("config.json")).unwrap(),
        "{\"own\": 1}"
    );

    let _ = std::fs::remove_dir_all(&repo);
    let _ = std::fs::remove_dir_all(&worktree);
}

/// An include path through a symlink to a hidden dir copies 0 files.
#[test]
fn an_include_below_a_linked_dir_copies_0_files() {
    let repo_dir = repo("linked-include");
    let hidden = crate::infra::fixture::temp_dir("linked-include-hidden");

    std::fs::write(hidden.join("id_ed25519"), "SECRET").unwrap();
    std::os::unix::fs::symlink(&hidden, repo_dir.join("link")).unwrap();
    std::fs::write(repo_dir.join(".worktreeinclude"), "link/id_ed25519\n").unwrap();
    sh(&repo_dir, "git worktree add -q -b t wt");
    let checkout = repo_dir.join("wt");

    let copied = copy_includes(&repo_dir, &checkout);

    assert_eq!(copied, [] as [String; 0]);
    assert!(!checkout.join("link").exists());

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn a_dir_with_an_unreadable_file_is_not_copied_into_itself() {
    let repo_dir = repo("nest");

    sh(
        &repo_dir,
        "mkdir certs && echo k > certs/a.pem && echo k > certs/b.pem && chmod 000 certs/b.pem && mkdir wt && echo certs > .worktreeinclude",
    );
    let _ = copy_includes(&repo_dir, &repo_dir.join("wt"));

    assert!(repo_dir.join("wt/certs/a.pem").is_file());
    assert!(!repo_dir.join("wt/certs/certs").exists());

    let _ = std::fs::remove_dir_all(repo_dir);
}

#[test]
fn an_env_file_in_a_dir_with_an_umlaut_is_included() {
    let repo_dir = repo("umlaut");

    sh(
        &repo_dir,
        "mkdir -p büro && echo x > büro/a.rs && git add büro/a.rs && echo S=1 > büro/.env",
    );

    assert_eq!(includes(&repo_dir), ["büro/.env"]);

    let _ = std::fs::remove_dir_all(repo_dir);
}
