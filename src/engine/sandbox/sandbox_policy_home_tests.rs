use super::tests::{git, inputs};
use super::*;

/// A $HOME with 1 known repo in it (`projects/app`, a `.git` dir, a `.env`), outside the temp dir.
struct Fixture {
    base: PathBuf,
    home: PathBuf,
    app: PathBuf,
}

fn home_fixture(name: &str) -> Fixture {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join(format!("sandbox-home-{name}-{}", std::process::id()));

    let _ = std::fs::remove_dir_all(&base);
    let home = base.join("home");
    let app = home.join("projects/app");

    std::fs::create_dir_all(app.join(".git/hooks")).unwrap();
    std::fs::write(app.join(".env"), "TOKEN=1").unwrap();
    std::fs::write(home.join(".zshrc"), "").unwrap();

    Fixture {
        base: base.canonicalize().unwrap(),
        home: home.canonicalize().unwrap(),
        app: app.canonicalize().unwrap(),
    }
}

fn home_inputs(template: Template, home: &Path, checkouts: Vec<PathBuf>, others: Vec<PathBuf>) -> Inputs {
    Inputs {
        home: home.to_path_buf(),
        checkouts,
        others,
        worktrees: home.join(".local/share/codehead/worktrees"),
        codehead: vec![home.join(".config/codehead")],
        access: Access {
            template: Some(template),
            rules: Vec::new(),
        },
        ..Inputs::default()
    }
}

/// A thread in $HOME: the harness writes its transcripts in its state dir there, its programs stay read only.
#[test]
fn a_home_thread_writes_the_harness_state_but_not_its_programs() {
    let home = PathBuf::from("/home/ada");
    let mut inputs = home_inputs(Template::Read, &home, vec![home.clone()], Vec::new());

    inputs.state = vec![home.join(".claude"), home.join(".codex")];

    let policy = build(&inputs);

    assert!(policy.write.contains(&home.join(".claude")));

    for name in [".claude", ".codex", ".cursor"] {
        assert!(!policy.protect.contains(&home.join(name)), "{name}");
    }

    for name in [".claude/settings.json", ".claude/hooks", ".codex/config.toml"] {
        assert!(policy.protect.contains(&home.join(name)), "{name}");
    }

    // the owner's setup: prompt files, editor and direnv files
    for name in [
        ".claude/skills",
        ".claude/commands",
        ".claude/CLAUDE.md",
        ".mcp.json",
        ".envrc",
        ".vscode",
    ] {
        assert!(!policy.protect.contains(&home.join(name)), "{name}");
    }
}

/// A checkout writes its editor, harness and direnv files (the owner's setup); its `.codehead` rules stay read only.
#[test]
fn a_checkout_writes_its_editor_and_harness_files() {
    let home = PathBuf::from("/home/ada");
    let policy = build(&home_inputs(Template::Read, &home, vec![home.join("app")], Vec::new()));

    for name in [
        "app/.claude",
        "app/.codex",
        "app/.mcp.json",
        "app/.vscode",
        "app/.envrc",
        "app/.cursor",
    ] {
        assert!(
            !policy.protect.iter().any(|path| path.starts_with(home.join(name))),
            "{name}"
        );
    }

    assert!(policy.protect.contains(&home.join("app/.codehead")));
}

/// A thread in $HOME writes all of it, except the shell's startup files and the other repos' git programs.
#[test]
fn a_home_thread_guards_the_shell_and_the_other_repos_in_every_template() {
    let fixture = home_fixture("guards");

    for template in [Template::Read, Template::Private, Template::Open] {
        let inputs = home_inputs(
            template,
            &fixture.home,
            vec![fixture.home.clone()],
            vec![fixture.app.clone()],
        );

        let policy = build(&inputs);

        assert!(policy.write.contains(&fixture.home), "{template:?}");
        assert!(policy.hide.contains(&fixture.app.join(".env")), "{template:?}");

        for path in [
            fixture.home.join(".zshrc"),
            fixture.app.join(".git/config"),
            fixture.app.join(".git/hooks"),
        ] {
            assert!(policy.protect.contains(&path), "{template:?}: {}", path.display());
        }

        for path in [
            fixture.app.join(".envrc"),
            fixture.app.join(".claude"),
            fixture.app.join(".vscode"),
        ] {
            assert!(!policy.protect.contains(&path), "{template:?}: {}", path.display());
        }
    }

    let _ = std::fs::remove_dir_all(&fixture.base);
}

/// `private` in $HOME: the other repos stay hidden, as in any other checkout.
#[test]
fn a_private_home_thread_hides_the_other_repos() {
    let fixture = home_fixture("private");
    let inputs = home_inputs(
        Template::Private,
        &fixture.home,
        vec![fixture.home.clone()],
        vec![fixture.app.clone()],
    );

    let policy = build(&inputs);

    assert!(policy.hide.contains(&fixture.app));

    let _ = std::fs::remove_dir_all(&fixture.base);
}

/// `open` writes editor and terminal configs in $HOME; a shell startup file only in a dotfiles checkout of the thread.
#[test]
fn open_writes_the_editor_configs_and_a_dotfiles_checkout() {
    let fixture = home_fixture("dotfiles");
    let dotfiles = fixture.home.join("projects/dotfiles");

    std::fs::create_dir_all(dotfiles.join("fish")).unwrap();
    std::fs::create_dir_all(fixture.home.join(".config")).unwrap();
    std::os::unix::fs::symlink(dotfiles.join("fish"), fixture.home.join(".config/fish")).unwrap();

    let policy = build(&home_inputs(
        Template::Open,
        &fixture.home,
        vec![dotfiles.clone()],
        vec![fixture.app.clone()],
    ));

    assert!(policy.protect.contains(&fixture.home.join(".zshrc")));
    assert!(!policy.protect.contains(&fixture.home.join(".config/fish")));

    for name in [
        ".config/nvim",
        ".config/ghostty",
        ".config/hypr",
        ".config/Code/User",
        ".tmux.conf",
    ] {
        assert!(!policy.protect.contains(&fixture.home.join(name)), "{name}");
    }

    let _ = std::fs::remove_dir_all(&fixture.base);
}

/// The accounts' logins stay hidden: an agent writes its own account's dir only.
#[test]
fn an_agent_writes_its_own_account_and_never_sees_the_others() {
    let home = PathBuf::from("/home/ada");
    let own = crate::engine::accounts::dir("codex", "tst-sandbox-own");
    let other = crate::engine::accounts::dir("codex", "tst-sandbox-other");

    std::fs::create_dir_all(&own).unwrap();
    std::fs::create_dir_all(&other).unwrap();
    let mut inputs = home_inputs(Template::Read, &home, vec![home.join("app")], Vec::new());

    inputs.state = vec![own.clone()];
    let policy = build(&inputs);
    let rules = policy.rules();

    let rule_of = |path: &Path| {
        rules
            .iter()
            .filter(|(_, rule_path)| path.canonicalize().is_ok_and(|real| real.starts_with(rule_path)))
            .max_by_key(|(_, rule_path)| rule_path.components().count())
            .map(|(rule, _)| *rule)
    };

    assert_eq!(rule_of(&own), Some(crate::infra::sandbox::Rule::Write));
    assert_eq!(rule_of(&other), Some(crate::infra::sandbox::Rule::Hide));

    std::fs::remove_dir_all(own).unwrap();
    std::fs::remove_dir_all(other).unwrap();
}

/// A write grant on a folder of repos, or on $HOME: their hooks and the shell's startup files stay read only.
#[test]
fn a_write_grant_on_a_parent_folder_keeps_the_guards_below() {
    let base = crate::infra::fixture::temp_dir("grant-parent").canonicalize().unwrap();
    let repo = base.join("projects/blog");

    std::fs::create_dir_all(&repo).unwrap();
    git(&repo, &["init", "-q"]);

    let guarded = |path: PathBuf| {
        let mut inputs = inputs(
            Template::Read,
            vec![crate::domain::sandbox_access::Rule {
                path,
                level: Level::Write,
            }],
        );

        inputs.home.clone_from(&base);
        inputs.others = vec![repo.clone()];
        build(&inputs).protect
    };

    let projects = guarded(base.join("projects"));
    let home = guarded(base.clone());

    assert!(projects.contains(&repo.join(".git/hooks")), "{projects:?}");
    assert!(!projects.contains(&base.join(".bashrc")));
    assert!(home.contains(&repo.join(".git/hooks")));
    assert!(home.contains(&base.join(".bashrc")));
}

/// Another space's SSH agent proxy lends its keys: the folder of the proxies is hidden.
#[test]
fn the_ssh_agent_proxies_are_hidden() {
    let run = PathBuf::from("/run/user/1/codehead");
    let policy = build(&Inputs {
        run: vec![run.clone()],
        ..inputs(Template::Open, Vec::new())
    });

    assert!(policy.hide.contains(&run.join("ssh-agent")), "{:?}", policy.hide);
}
