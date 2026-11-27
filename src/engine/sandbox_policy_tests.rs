use super::*;

use std::process::Command;

/// The probe each fake harness runs in the sandbox: 1 `name=yes|no` line per try.
const PROBE: &str = r#"#!/bin/sh
try() { if sh -c "$1" >/dev/null 2>&1; then echo "$2=yes"; else echo "$2=no"; fi; }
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
/// probe's answers.
fn probe(fixture: &Fixture, harness: &crate::engine::harnesses::Harness, template: Template) -> Vec<String> {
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

    String::from_utf8_lossy(&out.stdout).lines().map(String::from).collect()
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
        eprintln!("skipped: 0 sandbox on this machine ({why})");
        return;
    }

    let harness = crate::engine::harnesses::get("claude").unwrap();
    let fixture = fixture("open");

    let answers = probe(&fixture, harness, Template::Open);

    assert_eq!(answers, EXPECTED_OPEN);

    let _ = std::fs::remove_dir_all(&fixture.base);
}

/// The proof per drive (`private`): Claude Code (stream-json), Codex (app-server), an ACP harness.
#[test]
fn a_sandboxed_agent_of_each_harness_reads_0_keys_and_writes_only_its_worktree() {
    if let Err(why) = crate::infra::sandbox::backend() {
        eprintln!("skipped: 0 sandbox on this machine ({why})");
        return;
    }

    for name in ["claude", "codex", "opencode"] {
        let harness = crate::engine::harnesses::get(name).unwrap();
        let fixture = fixture(name);

        let answers = probe(&fixture, harness, Template::Private);

        assert_eq!(answers, EXPECTED, "harness {name}");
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
        tools: "",
    };

    for name in ["claude", "codex", "opencode"] {
        let harness = crate::engine::harnesses::get(name).unwrap();

        let (command, policy) = crate::engine::harness::harness_command(harness.bin, &spec, harness);
        let policy = policy.unwrap();

        assert_eq!(command.get_program(), program.as_os_str(), "harness {name}");
        assert!(command.get_args().any(|arg| arg == harness.bin));
        assert!(policy.hide.contains(&crate::infra::config::home().join(".ssh")));
        assert!(policy.write.contains(&fixture.worktree));
    }

    let _ = std::fs::remove_dir_all(&fixture.base);
}

#[test]
fn codex_keeps_its_own_sandbox_outside_plan_mode() {
    let agent = |mode: &str, sandbox: Option<&str>| crate::engine::roster::Agent {
        mode: mode.into(),
        sandbox: sandbox.map(String::from),
        ..Default::default()
    };

    assert_eq!(codex_sandbox(&agent("plan", None), true), "read-only");
    assert_eq!(
        codex_sandbox(&agent("autopilot", Some("off")), false),
        "danger-full-access"
    );

    if cfg!(target_os = "linux") {
        assert_eq!(codex_sandbox(&agent("autopilot", None), true), "workspace-write");
        assert_eq!(codex_sandbox(&agent("supervised", None), false), "workspace-write");
    }
}

#[test]
fn claude_settings_turn_its_sandbox_on_and_fail_without_it() {
    let policy = Policy {
        write: vec![std::env::temp_dir()],
        ..Policy::default()
    };

    let settings = claude_settings(&policy, 4100);

    assert_eq!(settings["sandbox"]["enabled"], true);
    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert_eq!(settings["sandbox"]["network"]["httpProxyPort"], 4100);
    assert_eq!(
        settings["sandbox"]["filesystem"]["allowWrite"][0],
        std::env::temp_dir().display().to_string()
    );
}

#[test]
fn caches_write_but_their_programs_stay_read_only() {
    let inputs = Inputs {
        home: PathBuf::from("/home/ada"),
        ..Inputs::default()
    };

    let policy = build(&inputs);

    assert!(policy.write.contains(&PathBuf::from("/home/ada/.cargo")));
    assert!(policy.protect.contains(&PathBuf::from("/home/ada/.cargo/bin")));
    assert!(
        policy
            .hide
            .contains(&PathBuf::from("/home/ada/.cargo/credentials.toml"))
    );
    assert!(policy.hide.contains(&PathBuf::from("/home/ada/.aws")));
}

/// bwrap + socat on the machine: Claude Code gets its own sandbox inside codehead's.
#[test]
fn claude_code_sandbox_turns_on_where_it_can_start() {
    let bwrap = matches!(crate::infra::sandbox::backend(), Ok(Backend::Bwrap(_)));

    if !bwrap || crate::infra::sandbox::on_path("socat").is_none() {
        eprintln!("skipped: 0 bwrap + socat on this machine");
        return;
    }

    let settings = claude_sandbox(&Policy::default()).expect("Claude Code's sandbox on");

    assert_eq!(settings["sandbox"]["failIfUnavailable"], true);
    assert!(
        settings["sandbox"]["network"]["httpProxyPort"]
            .as_u64()
            .is_some_and(|port| port > 0)
    );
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
        tools: "",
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
