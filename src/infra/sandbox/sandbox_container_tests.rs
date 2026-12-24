use std::path::{Path, PathBuf};

use super::{Container, Source, args, build_tag, parse_jsonc, source};
use crate::infra::sandbox::Policy;

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("codehead-container-{}-{name}", std::process::id()));

    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn devcontainer_json_reads_with_comments_and_trailing_commas() {
    let text = r#"{
        // the image
        "image": "mcr.microsoft.com/devcontainers/rust:1", /* pinned */
        "features": {"a": "http://x//y",},
    }"#;

    let value = parse_jsonc(text).unwrap();

    assert_eq!(value["image"], "mcr.microsoft.com/devcontainers/rust:1");
    assert_eq!(value["features"]["a"], "http://x//y");
}

#[test]
fn the_image_comes_from_devcontainer_else_the_setting() {
    let with_image = temp("image");
    let with_file = temp("file");
    let without = temp("none");

    std::fs::create_dir_all(with_image.join(".devcontainer")).unwrap();
    std::fs::write(
        with_image.join(".devcontainer/devcontainer.json"),
        r#"{"image": "node:22"}"#,
    )
    .unwrap();
    std::fs::create_dir_all(with_file.join(".devcontainer")).unwrap();
    std::fs::write(
        with_file.join(".devcontainer/devcontainer.json"),
        r#"{"build": {"dockerfile": "Dockerfile", "context": ".."}}"#,
    )
    .unwrap();
    std::fs::write(with_file.join(".devcontainer/Dockerfile"), "FROM x\n").unwrap();
    let outside = temp("outside");

    std::fs::create_dir_all(outside.join(".devcontainer")).unwrap();
    std::fs::write(outside.join(".devcontainer/Dockerfile"), "FROM x\n").unwrap();
    std::fs::write(
        outside.join(".devcontainer/devcontainer.json"),
        r#"{"build": {"dockerfile": "Dockerfile", "context": "../../.."}}"#,
    )
    .unwrap();

    assert_eq!(source(&with_image, "base"), Source::Image("node:22".into()));
    assert_eq!(
        source(&with_file, "base"),
        Source::Dockerfile {
            file: with_file.join(".devcontainer/Dockerfile").canonicalize().unwrap(),
            context: with_file.canonicalize().unwrap(),
        }
    );

    // a build context outside the checkout (`../../..`: maybe $HOME): the setting's image
    assert_eq!(source(&outside, "base"), Source::Default("base".into()));
    assert_eq!(source(&without, "base"), Source::Default("base".into()));
}

#[test]
fn a_changed_dockerfile_gets_a_new_tag() {
    let (one, other) = (temp("tag-one"), temp("tag-other"));

    assert_ne!(build_tag("FROM a", &one), build_tag("FROM b", &one));
    assert_eq!(build_tag("FROM a", &one), build_tag("FROM a", &other));
}

/// 2 repos with the same Dockerfile text and other copied files: 2 images. The same files: 1 (each worktree of a repo).
#[test]
fn copied_files_are_part_of_the_tag() {
    let text = "FROM node:22\nCOPY --chown=node package.json /app/\nCOPY --from=base /x /y\n";
    let [one, other, same] = ["copied-one", "copied-other", "copied-same"].map(temp);

    for (dir, package) in [(&one, "{}"), (&other, "{\"a\": 1}"), (&same, "{}")] {
        std::fs::write(dir.join("package.json"), package).unwrap();
    }

    assert_ne!(build_tag(text, &one), build_tag(text, &other));
    assert_eq!(build_tag(text, &one), build_tag(text, &same));
}

#[test]
fn the_policy_becomes_mounts_at_the_same_paths() {
    let root = temp("mounts");
    let worktree = root.join("wt");
    let secret = root.join("secret");
    let config = worktree.join(".git-config");

    for dir in [&worktree, &secret] {
        std::fs::create_dir_all(dir).unwrap();
    }

    std::fs::write(&config, "").unwrap();
    let policy = Policy {
        write: vec![worktree.clone()],
        hide: vec![secret.clone()],
        protect: vec![config.clone()],
        ..Policy::default()
    };
    let container = Container {
        engine: PathBuf::from("/usr/bin/docker"),
        image: "node:22".into(),
    };

    let args: Vec<String> = args(
        &container,
        &policy,
        "claude",
        &worktree,
        Path::new("/opt/codehead/codehead"),
    )
    .iter()
    .map(|arg| arg.to_string_lossy().into_owned())
    .collect();
    let real = |path: &Path| path.canonicalize().unwrap().display().to_string();
    let pair = |flag: &str, value: String| args.windows(2).any(|window| window[0] == flag && window[1] == value);

    assert!(pair("--volume", format!("{0}:{0}", real(&worktree))), "{args:?}");
    assert!(pair("--volume", format!("{0}:{0}:ro", real(&config))), "{args:?}");
    assert!(pair("--tmpfs", real(&secret)), "{args:?}");

    // codehead's tools and the agent's own state work in there too
    for name in ["CODEHEAD_TOKEN", "CLAUDE_CONFIG_DIR", "OPENCODE_CONFIG"] {
        assert!(pair("--env", name.into()), "{name}");
    }

    assert!(pair("--workdir", worktree.display().to_string()));
    assert!(pair("--env", "CODEHEAD_SANDBOXED=container".into()));
    assert!(args.ends_with(&["node:22".into(), "claude".into()]));
    assert!(!args.iter().any(|arg| arg.contains("GH_TOKEN")));
}
