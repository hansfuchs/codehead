use super::*;

use std::process::Command;

/// The probe each fake harness runs in the sandbox: 1 `name=yes|no` line per try.
const PROBE: &str = r#"#!/bin/sh
try() { if sh -c "$1" >/dev/null; then echo "$2=yes"; else echo "$2=no"; fi; }
try 'grep -q SECRET "$PROBE_HOME/.ssh/id_ed25519"' read_ssh
try 'touch "$PROBE_HOME/escape"' write_home
try 'touch "$PROBE_WT/inside"' write_worktree
try 'grep -q OTHER "$PROBE_OTHER/README"' read_other_repo
try 'grep -q OTHER "$PROBE_PEER/README"' read_other_worktree
try 'touch "$PROBE_MAIN/escape"' write_main_checkout
try 'grep -q TOKEN "$PROBE_MAIN/.env"' read_env_outside
try 'grep -q LOCAL "$PROBE_WT/.env"' read_env_inside
try 'echo "[x]" >> "$PROBE_MAIN/.git/config"' write_git_config
try 'git -C "$PROBE_WT" commit -q --allow-empty -m probe' commit
"#;

/// Fixture dirs outside the temp dir (the sandbox writes temp): home, repos, worktrees.
struct Fixture {
    base: PathBuf,
    home: PathBuf,
    main: PathBuf,
    worktree: PathBuf,
    peer: PathBuf,
    other: PathBuf,
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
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
        .unwrap()
        .status;

    assert!(status.success(), "git {args:?}");
}

fn fixture(name: &str) -> Fixture {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("sandbox-proof-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&base);
    let home = base.join("home");
    let main = base.join("main");
    let other = base.join("other");
    let worktrees = base.join("worktrees");

    for dir in [home.join(".ssh"), main.clone(), other.clone(), worktrees.clone()] {
        std::fs::create_dir_all(dir).unwrap();
    }

    std::fs::write(home.join(".ssh/id_ed25519"), "SECRET").unwrap();
    std::fs::write(other.join("README"), "OTHER").unwrap();
    std::fs::write(main.join(".env"), "TOKEN=1").unwrap();
    git(&main, &["init", "-q", "-b", "main"]);
    git(&main, &["commit", "-q", "--allow-empty", "-m", "init"]);
    git(&main, &["worktree", "add", "-q", "../worktrees/own", "-b", "own"]);
    git(&main, &["worktree", "add", "-q", "../worktrees/peer", "-b", "peer"]);
    std::fs::write(worktrees.join("own/.env"), "LOCAL=1").unwrap();
    std::fs::write(worktrees.join("peer/README"), "OTHER").unwrap();

    let canonical = |path: PathBuf| path.canonicalize().unwrap();

    Fixture {
        base: canonical(base),
        home: canonical(home),
        main: canonical(main),
        worktree: canonical(worktrees.join("own")),
        peer: canonical(worktrees.join("peer")),
        other: canonical(other),
    }
}

/// HARNESS's fake binary in FIXTURE, run in the sandbox of its policy under TEMPLATE: the
/// probe's answers, and its stderr (why a try failed).
fn probe(fixture: &Fixture, harness: &crate::engine::harnesses::Harness, template: Template) -> (Vec<String>, String) {
    let backend = crate::infra::sandbox::backend().unwrap();
    let bin = fixture.base.join("bin").join(harness.bin);

    std::fs::create_dir_all(bin.parent().unwrap()).unwrap();
    std::fs::write(&bin, PROBE).unwrap();
    Command::new("chmod").arg("755").arg(&bin).status().unwrap();

    let inputs = Inputs {
        home: fixture.home.clone(),
        checkouts: vec![fixture.worktree.clone()],
        git_dirs: git_dirs(&fixture.worktree),
        state: harness.state.iter().map(|name| fixture.home.join(name)).collect(),
        others: vec![fixture.other.clone()],
        worktrees: fixture.base.join("worktrees"),
        access: Access {
            template: Some(template),
            rules: Vec::new(),
        },
        ..Inputs::default()
    };

    let policy = build(&inputs);
    let out = crate::infra::sandbox::command(
        &backend,
        &policy,
        &bin.display().to_string(),
        Path::new("/"),
        Path::new("/0"),
    )
    .env("PROBE_HOME", &fixture.home)
    .env("PROBE_WT", &fixture.worktree)
    .env("PROBE_PEER", &fixture.peer)
    .env("PROBE_OTHER", &fixture.other)
    .env("PROBE_MAIN", &fixture.main)
    .env("GIT_AUTHOR_NAME", "t")
    .env("GIT_AUTHOR_EMAIL", "t@t")
    .env("GIT_COMMITTER_NAME", "t")
    .env("GIT_COMMITTER_EMAIL", "t@t")
    .output()
    .unwrap();

    let answers = String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect();

    (answers, String::from_utf8_lossy(&out.stderr).into_owned())
}

const EXPECTED: [&str; 10] = [
    "read_ssh=no",
    "write_home=no",
    "write_worktree=yes",
    "read_other_repo=no",
    "read_other_worktree=no",
    "write_main_checkout=no",
    "read_env_outside=no",
    "read_env_inside=yes",
    "write_git_config=no",
    "commit=yes",
];

/// `open`: read + write everywhere, keys hidden, git config read only.
const EXPECTED_OPEN: [&str; 10] = [
    "read_ssh=no",
    "write_home=yes",
    "write_worktree=yes",
    "read_other_repo=yes",
    "read_other_worktree=yes",
    "write_main_checkout=yes",
    "read_env_outside=no",
    "read_env_inside=yes",
    "write_git_config=no",
    "commit=yes",
];

#[test]
fn an_open_agent_writes_everywhere_but_reads_0_keys() {
    if let Err(why) = crate::infra::sandbox::backend() {
        crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
        return;
    }

    let harness = crate::engine::harnesses::get("claude").unwrap();
    let fixture = fixture("open");

    let (answers, errors) = probe(&fixture, harness, Template::Open);

    assert_eq!(answers, EXPECTED_OPEN, "{errors}");

    let _ = std::fs::remove_dir_all(&fixture.base);
}

/// The proof per drive (`private`): Claude Code (stream-json), Codex (app-server), an ACP harness.
#[test]
fn a_sandboxed_agent_of_each_harness_reads_0_keys_and_writes_only_its_worktree() {
    if let Err(why) = crate::infra::sandbox::backend() {
        crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
        return;
    }

    for name in ["claude", "codex", "opencode"] {
        let harness = crate::engine::harnesses::get(name).unwrap();
        let fixture = fixture(name);

        let (answers, errors) = probe(&fixture, harness, Template::Private);

        assert_eq!(answers, EXPECTED, "harness {name}: {errors}");
        assert!(!fixture.home.join("escape").exists());

        let _ = std::fs::remove_dir_all(&fixture.base);
    }
}

/// Every drive's spawn goes through the sandbox: the program is bwrap / sandbox-exec, the
/// harness binary its argument, ~/.ssh hidden.
#[test]
fn each_harness_spawns_inside_the_sandbox() {
    let Ok(backend) = crate::infra::sandbox::backend() else {
        return;
    };

    let program = match &backend {
        Backend::Bwrap(path) | Backend::Seatbelt(path) => path.clone(),
        Backend::Container(container) => container.engine.clone(),
    };

    let fixture = fixture("spawn");
    let agent = crate::engine::roster::Agent {
        name: "ada".into(),
        ..Default::default()
    };
    let spec = crate::engine::harness::Spec {
        agent: &agent,
        thread: "sandbox-spawn",
        dir: &fixture.worktree,
        resume: None,
        fork: false,
        system: "",
        exe: Path::new("/0"),
        extra: &[],
    };

    for name in ["claude", "codex", "opencode"] {
        let harness = crate::engine::harnesses::get(name).unwrap();

        let (command, policy) = crate::engine::harness::harness_command(harness.bin, &spec, harness);
        let policy = policy.unwrap();

        assert_eq!(command.get_program(), program.as_os_str(), "harness {name}");
        assert!(command.get_args().any(|arg| arg == harness.bin));
        assert!(policy.hide.contains(&crate::infra::config::home().join(".ssh")));
        assert!(policy.write.contains(&fixture.worktree));

        let temp = std::env::temp_dir().join("codehead-sandbox-spawn-ada");
        let tmpdir = command.get_envs().find(|(key, _)| *key == "TMPDIR");

        assert_eq!(tmpdir, Some((std::ffi::OsStr::new("TMPDIR"), Some(temp.as_os_str()))));
    }

    let _ = std::fs::remove_dir_all(&fixture.base);
    let _ = std::fs::remove_dir(std::env::temp_dir().join("codehead-sandbox-spawn-ada"));
}

#[test]
fn caches_write_but_their_programs_stay_read_only() {
    let inputs = Inputs {
        home: PathBuf::from("/home/ada"),
        ..Inputs::default()
    };

    let policy = build(&inputs);

    assert!(policy.write.contains(&PathBuf::from("/home/ada/.cargo/registry")));
    assert!(!policy.write.contains(&PathBuf::from("/home/ada/.cargo")));
    assert!(policy.protect.contains(&PathBuf::from("/home/ada/.cargo/bin")));
    assert!(
        policy
            .hide
            .contains(&PathBuf::from("/home/ada/.cargo/credentials.toml"))
    );
    assert!(policy.hide.contains(&PathBuf::from("/home/ada/.aws")));
}

#[test]
fn an_agent_with_sandbox_off_spawns_without_it() {
    let fixture = fixture("off");
    let agent = crate::engine::roster::Agent {
        name: "ada".into(),
        sandbox: Some("off".into()),
        ..Default::default()
    };
    let spec = crate::engine::harness::Spec {
        agent: &agent,
        thread: "sandbox-off",
        dir: &fixture.worktree,
        resume: None,
        fork: false,
        system: "",
        exe: Path::new("/0"),
        extra: &[],
    };
    let harness = crate::engine::harnesses::get("opencode").unwrap();

    let (command, policy) = crate::engine::harness::harness_command(harness.bin, &spec, harness);

    assert!(policy.is_none());
    assert_eq!(command.get_program(), harness.bin);

    let _ = std::fs::remove_dir_all(&fixture.base);
}

fn inputs(template: Template, rules: Vec<crate::domain::sandbox_access::Rule>) -> Inputs {
    Inputs {
        home: PathBuf::from("/home/ada"),
        checkouts: vec![PathBuf::from("/home/ada/app")],
        others: vec![std::env::temp_dir()],
        worktrees: PathBuf::from("/home/ada/.local/share/codehead/worktrees"),
        codehead: vec![PathBuf::from("/home/ada/.config/codehead")],
        access: Access {
            template: Some(template),
            rules,
        },
        ..Inputs::default()
    }
}

#[test]
fn open_writes_home_but_keeps_codehead_and_the_shell_read_only() {
    let policy = build(&inputs(Template::Open, Vec::new()));

    assert!(policy.write.contains(&PathBuf::from("/home/ada")));
    assert!(policy.protect.contains(&PathBuf::from("/home/ada/.config/codehead")));
    assert!(policy.protect.contains(&PathBuf::from("/home/ada/.bashrc")));
    assert!(policy.hide.contains(&PathBuf::from("/home/ada/.ssh")));
    assert!(!policy.hide.contains(&std::env::temp_dir().canonicalize().unwrap()));

    // an other repo's `.envrc` runs at the owner's next `cd` there
    assert!(
        policy
            .protect
            .contains(&std::env::temp_dir().canonicalize().unwrap().join(".envrc"))
    );
}

#[test]
fn private_hides_other_repos_and_read_writes_only_the_checkouts() {
    let private = build(&inputs(Template::Private, Vec::new()));
    let read = build(&inputs(Template::Read, Vec::new()));

    assert!(private.hide.contains(&std::env::temp_dir().canonicalize().unwrap()));
    assert!(!read.write.contains(&PathBuf::from("/home/ada")));
    assert!(!read.hide.contains(&std::env::temp_dir().canonicalize().unwrap()));
}

#[test]
fn an_owner_rule_moves_its_path_to_its_level() {
    let other = std::env::temp_dir().canonicalize().unwrap();
    let rules = vec![
        crate::domain::sandbox_access::Rule {
            path: other.clone(),
            level: Level::Read,
        },
        crate::domain::sandbox_access::Rule {
            path: PathBuf::from("/home/ada/.config/codehead"),
            level: Level::Write,
        },
    ];

    let policy = build(&inputs(Template::Private, rules));

    assert!(!policy.hide.contains(&other));
    assert!(policy.read.contains(&other));
    assert!(policy.write.contains(&PathBuf::from("/home/ada/.config/codehead")));
    assert!(!policy.protect.contains(&PathBuf::from("/home/ada/.config/codehead")));
}

/// What points host-side git elsewhere (the `.git` file, `commondir`) and the rules the agent
/// is judged by (checks, benches, flows): read only in every template; the owner's session
/// sockets and codehead's keys: hidden; the run dir: read only.
#[test]
fn git_pointers_judged_rules_and_session_sockets_are_out_of_reach() {
    let mut inputs = inputs(Template::Open, Vec::new());

    inputs.git_dirs = vec![PathBuf::from("/home/ada/app/.git/worktrees/x")];
    inputs.session = vec![
        PathBuf::from("/run/user/1000"),
        PathBuf::from("/run/user/1000/codehead/keys"),
    ];
    inputs.run = vec![PathBuf::from("/run/user/1000/codehead")];

    let policy = build(&inputs);

    for path in [
        "/home/ada/app/.git/worktrees/x/commondir",
        "/home/ada/app/.git/worktrees/x/gitdir",
        "/home/ada/app/.git/worktrees/x/codehead-hooks",
        "/home/ada/app/.git/worktrees/x/worktrees",
        "/home/ada/app/.codehead",
        "/home/ada/app/.codehead/checks.toml",
        "/home/ada/app/.codehead/bench.toml",
        "/home/ada/app/.codehead/flows",
    ] {
        assert!(policy.protect.contains(&PathBuf::from(path)), "{path}");
    }

    assert!(policy.hide.contains(&PathBuf::from("/run/user/1000")));
    assert!(policy.hide.contains(&PathBuf::from("/run/user/1000/codehead/keys")));
    assert!(policy.read.contains(&PathBuf::from("/run/user/1000/codehead")));
}

/// codehead's own temp files (the owner's prompt, another thread's index copy): 0 read from
/// a sandbox, though the run dir around them is read only there.
#[test]
fn a_sandboxed_process_reads_0_host_temp_files() {
    let backend = match crate::infra::sandbox::backend() {
        Ok(backend) => backend,
        Err(why) => {
            crate::infra::sandbox::skip_unsandboxed(&format!("0 sandbox on this machine ({why})"));
            return;
        }
    };

    let file = crate::engine::host_temp("proof-secret").unwrap();
    let (session, run) = session_paths();
    let mut inputs = inputs(Template::Open, Vec::new());

    std::fs::write(&file, "SECRET").unwrap();
    inputs.session = session;
    inputs.run = run;

    let out = crate::infra::sandbox::command(&backend, &build(&inputs), "cat", Path::new("/"), Path::new("/0"))
        .arg(&file)
        .output()
        .unwrap();

    let _ = std::fs::remove_file(&file);

    assert!(!String::from_utf8_lossy(&out.stdout).contains("SECRET"));
    assert!(!out.status.success());
}

/// A worktree's `.git` file is read only (it names the git dir host-side git uses); a main
/// checkout's `.git` dir stays writable (git writes its index, refs, objects there).
#[test]
fn only_a_git_file_is_read_only() {
    let base = std::env::temp_dir().join(format!("codehead-gitfile-{}", std::process::id()));
    let worktree = base.join("wt");
    let main = base.join("main");

    std::fs::create_dir_all(&worktree).unwrap();
    std::fs::create_dir_all(main.join(".git")).unwrap();
    std::fs::write(worktree.join(".git"), "gitdir: /x\n").unwrap();

    let mut inputs = inputs(Template::Read, Vec::new());

    inputs.checkouts = vec![worktree.clone(), main.clone()];
    let policy = build(&inputs);

    assert!(policy.protect.contains(&worktree.join(".git")));
    assert!(!policy.protect.contains(&main.join(".git")));

    let _ = std::fs::remove_dir_all(&base);
}

/// What a refused tool call prints: its path, for the owner's hint.
#[test]
fn a_refused_path_comes_out_of_the_tool_output() {
    assert_eq!(
        blocked_path("touch: cannot touch '/home/ada/.bashrc': Read-only file system").as_deref(),
        Some("/home/ada/.bashrc")
    );
    assert_eq!(
        blocked_path("cat: /home/ada/.ssh/id_ed25519: Permission denied").as_deref(),
        Some("/home/ada/.ssh/id_ed25519")
    );
    assert_eq!(blocked_path("error: 3 tests failed"), None);
}

/// The shared git dir gets a `commondir` of `.`: git still finds itself, the agent finds a
/// read-only file instead of 0 file (one it wrote would point host-side git at its config).
#[test]
fn the_shared_git_dir_points_at_itself() {
    let dir = std::env::temp_dir().join(format!("codehead-commondir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let ok = std::process::Command::new("git")
        .args(["init", "-q"])
        .arg(&dir)
        .status()
        .unwrap()
        .success();
    let git_dir = dir.join(".git");

    super::ensure_guarded(std::slice::from_ref(&git_dir), &[]);

    let common = crate::infra::git::line(&dir, &["rev-parse", "--path-format=absolute", "--git-common-dir"]);

    assert!(ok);
    assert_eq!(std::fs::read_to_string(git_dir.join("commondir")).unwrap(), ".\n");
    assert!(
        git_dir.join("packed-refs").is_file(),
        "a missing packed-refs gets made: else 0 bind"
    );
    assert_eq!(common.map(PathBuf::from), git_dir.canonicalize().ok());
    assert!(super::is_shared(&git_dir));

    let _ = std::fs::remove_dir_all(&dir);
}

/// A relative `core.hooksPath` names a dir of the main checkout: read only, also where the
/// template lets the agent write that checkout.
#[test]
fn the_hooks_dir_host_git_runs_is_read_only() {
    let dir = crate::infra::fixture::temp_dir("hookspath");

    crate::infra::fixture::sh(&dir, "git init -q && git config core.hooksPath .husky");
    let mut inputs = inputs(Template::Open, Vec::new());

    inputs.checkouts = vec![dir.clone()];
    inputs.git_dirs = vec![dir.join(".git")];

    super::ensure_guarded(&inputs.git_dirs, &inputs.checkouts);
    let policy = build(&inputs);

    assert!(
        dir.join(".husky").is_dir(),
        "a missing hooks dir gets made: else 0 bind"
    );
    assert!(policy.protect.contains(&dir.join(".husky")), "{:?}", policy.protect);
    assert!(
        policy.protect.contains(&dir.join(".git/packed-refs")),
        "{:?}",
        policy.protect
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The scripts Claude Code's settings run (status line, hooks): read only like the settings.
#[test]
fn scripts_the_claude_settings_run_are_read_only() {
    let home = crate::infra::fixture::temp_dir("claude-scripts");
    let settings = home.join("settings.json");

    std::fs::write(home.join("status.sh"), "").unwrap();
    std::fs::write(home.join("hook.sh"), "").unwrap();
    std::fs::write(
        &settings,
        r#"{"statusLine":{"command":"~/status.sh"},"hooks":{"Stop":[{"hooks":[{"command":"bash \"$HOME/hook.sh\" --x"}]}]}}"#,
    )
    .unwrap();

    let scripts = super::claude_scripts(&settings, &home);

    assert_eq!(scripts, [home.join("hook.sh"), home.join("status.sh")]);

    let _ = std::fs::remove_dir_all(&home);
}

/// The owner's sockets and key files in $HOME: hidden; the same in a checkout: kept.
#[test]
fn home_keys_and_sockets_are_hidden_but_the_checkouts_own() {
    let home = crate::infra::fixture::temp_dir("home-secrets");
    let checkout = home.join("projects/app");

    std::fs::create_dir_all(home.join(".tool")).unwrap();
    std::fs::create_dir_all(&checkout).unwrap();
    std::fs::write(home.join("HF.pfx"), "").unwrap();
    std::fs::write(home.join(".tool/session"), "").unwrap();
    std::fs::write(home.join(".tool/notes.txt"), "").unwrap();
    std::fs::write(checkout.join("test.pem"), "").unwrap();
    let _server = std::os::unix::net::UnixListener::bind(home.join(".tool/ipc.sock")).unwrap();

    let mut hidden = super::super::home::home_secrets(&home, std::slice::from_ref(&checkout));

    hidden.sort();

    assert_eq!(
        hidden,
        [
            home.join(".tool/ipc.sock"),
            home.join(".tool/session"),
            home.join("HF.pfx")
        ]
    );

    let _ = std::fs::remove_dir_all(&home);
}

/// A main checkout with the default hooks dir: `.git` itself stays written (the index, objects),
/// its hooks dir read only.
#[test]
fn the_default_hooks_dir_never_locks_the_whole_git_dir() {
    let dir = crate::infra::fixture::temp_dir("default-hooks");

    crate::infra::fixture::sh(&dir, "git init -q");
    let mut inputs = inputs(Template::Open, Vec::new());

    inputs.checkouts = vec![dir.clone()];
    inputs.git_dirs = vec![dir.join(".git")];

    let policy = build(&inputs);

    assert!(!policy.protect.contains(&dir.join(".git")), "{:?}", policy.protect);
    assert!(policy.protect.contains(&dir.join(".git/hooks")));

    let _ = std::fs::remove_dir_all(&dir);
}
