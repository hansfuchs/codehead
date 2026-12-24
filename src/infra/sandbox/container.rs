//! The container tier: each harness in Docker or Podman, the policy's paths bind-mounted at the same paths.

use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{Endpoint, Network, Policy, Rule};

/// The image when the repo names none: a devcontainer base with git, curl, a shell.
pub(crate) const DEFAULT_IMAGE: &str = "mcr.microsoft.com/devcontainers/base:ubuntu";

/// Env vars the harness gets from codehead's environment (`-e NAME`: the value of the docker process).
const PASSED: [&str; 35] = [
    "CODEHEAD_THREAD",
    "CODEHEAD_AGENT",
    "CODEHEAD_TOKEN",
    "CODEHEAD_HOME_REPO",
    "CODEHEAD_PORT",
    "CODEHEAD_RUN",
    "CODEHEAD_HOST_RUN",
    "PORTLESS_PREFIX",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
    "CLAUDE_CODE_ARTIFACT",
    "NVIM_LOG_FILE",
    // the logins the sandbox hides (`engine::logins`)
    "CLAUDE_CODE_OAUTH_TOKEN",
    "AGENT_CLI_CREDENTIAL_STORE",
    "CODEX_HOME",
    "CLAUDE_CONFIG_DIR",
    "OPENCODE_CONFIG",
    "ANTHROPIC_API_KEY",
    "OPENAI_API_KEY",
    "OPENROUTER_API_KEY",
    "GEMINI_API_KEY",
    "PATH",
    "HOME",
    "USER",
    "TERM",
    "LANG",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "NODE_USE_ENV_PROXY",
    // curl reads only the lower-case `http_proxy`
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "no_proxy",
];

/// The container engine and the image of 1 harness run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Container {
    /// docker or podman.
    pub engine: PathBuf,
    pub image: String,
}

/// docker, else podman, on $PATH. Err: neither.
pub(crate) fn engine() -> Result<PathBuf, String> {
    crate::infra::paths::which("docker")
        .or_else(|| crate::infra::paths::which("podman"))
        .ok_or_else(|| "0 docker or podman on PATH".into())
}

/// The `docker run` arguments of BIN under POLICY. EXE: codehead (its dir holds the git and gh shims).
pub(crate) fn args(container: &Container, policy: &Policy, bin: &str, cwd: &Path, exe: &Path) -> Vec<OsString> {
    // never the host's network (its loopback services, abstract sockets); a proxy: 0 network but codehead's bridge
    let network = match policy.network {
        Network::Proxy(_) => "none",
        Network::On => "bridge",
    };

    let mut out: Vec<OsString> = [
        "run",
        "--rm",
        "-i",
        "--init",
        "--network",
        network,
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
    ]
    .map(OsString::from)
    .to_vec();

    // SAFETY: getuid / getgid have 0 failure modes.
    let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };

    out.extend(["--user".into(), format!("{uid}:{gid}").into()]);

    // rootless podman: the owner's uid inside too, so files in the worktree stay the owner's
    if container.engine.file_name().is_some_and(|name| name == "podman") {
        out.push("--userns=keep-id".into());
    }

    out.extend(["--workdir".into(), cwd.as_os_str().to_os_string()]);

    for (rule, path) in policy.rules() {
        out.extend(mount(rule, &path));
    }

    for dir in tool_dirs(bin, exe) {
        out.extend(["--volume".into(), format!("{0}:{0}:ro", dir.display()).into()]);
    }

    for name in PASSED {
        out.extend(["--env".into(), name.into()]);
    }

    for (key, value) in super::git_config_env(&policy.git_config, 0) {
        out.extend(["--env".into(), format!("{key}={value}").into()]);
    }

    out.extend([
        "--env".into(),
        format!("{}=container", super::MARK).into(),
        container.image.clone().into(),
    ]);

    if let Network::Proxy(Endpoint::Unix(socket)) = &policy.network {
        out.extend([
            exe.as_os_str().to_os_string(),
            "sandbox-bridge".into(),
            socket.as_os_str().to_os_string(),
            super::BRIDGE_PORT.to_string().into(),
            "--".into(),
        ]);
    }

    out.push(bin.into());

    out
}

/// The mount of 1 rule of the policy.
fn mount(rule: Rule, path: &Path) -> Vec<OsString> {
    let shown = path.display();

    match rule {
        Rule::Hide if path.is_dir() => vec!["--tmpfs".into(), path.as_os_str().to_os_string()],
        Rule::Hide => vec!["--volume".into(), format!("/dev/null:{shown}:ro").into()],
        Rule::Write | Rule::Layered => vec!["--volume".into(), format!("{shown}:{shown}").into()],
        Rule::Read | Rule::Protect => vec!["--volume".into(), format!("{shown}:{shown}:ro").into()],
    }
}

/// The dirs the harness needs from this machine, read only: BIN's real dir, codehead's dir (shims, MCP server).
fn tool_dirs(bin: &str, exe: &Path) -> Vec<PathBuf> {
    let real_bin = crate::infra::paths::which(bin)
        .or_else(|| Some(PathBuf::from(bin)).filter(|path| path.is_absolute()))
        .and_then(|path| path.canonicalize().ok());

    let mut dirs: Vec<PathBuf> = [real_bin.as_deref(), Some(exe)]
        .into_iter()
        .flatten()
        .filter_map(Path::parent)
        .map(Path::to_path_buf)
        .collect();

    // the run dir comes with the policy (`read`): a 2nd mount of it makes docker refuse
    dirs.retain(|dir| dir.exists() && dir != Path::new("/"));
    dirs.sort();
    dirs.dedup();

    dirs
}

/// What `.devcontainer/` asks for: an image, or a Dockerfile (its path, the build context).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Image(String),
    Dockerfile { file: PathBuf, context: PathBuf },
    Default(String),
}

/// The devcontainer file of the checkout DIR: `.devcontainer/devcontainer.json`, else `.devcontainer.json`.
fn devcontainer_file(dir: &Path) -> Option<PathBuf> {
    [".devcontainer/devcontainer.json", ".devcontainer.json"]
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

/// The image source of the checkout DIR; FALLBACK: the `container_image` setting.
pub(crate) fn source(dir: &Path, fallback: &str) -> Source {
    let fallback = || Source::Default(fallback.to_string());

    let Some(file) = devcontainer_file(dir) else {
        return fallback();
    };
    let Some(config) = std::fs::read_to_string(&file).ok().and_then(|text| parse_jsonc(&text)) else {
        return fallback();
    };
    if let Some(image) = config["image"].as_str().filter(|image| !image.is_empty()) {
        return Source::Image(image.to_string());
    }

    let base = file.parent().unwrap_or(dir);
    let build = &config["build"];
    let dockerfile = build["dockerfile"].as_str().or_else(|| config["dockerFile"].as_str());
    let Some(name) = dockerfile else {
        return fallback();
    };

    // the repo's file names the build context: outside the checkout it would copy the owner's keys into the image
    let inside = |path: PathBuf| {
        let real = path.canonicalize().ok()?;

        dir.canonicalize()
            .is_ok_and(|root| real.starts_with(root))
            .then_some(real)
    };

    match (
        inside(base.join(name)),
        inside(base.join(build["context"].as_str().unwrap_or("."))),
    ) {
        (Some(file), Some(context)) => Source::Dockerfile { file, context },
        _ => fallback(),
    }
}

/// devcontainer.json is JSONC: `//` and `/* */` comments, trailing commas.
pub(crate) fn parse_jsonc(text: &str) -> Option<serde_json::Value> {
    let mut plain = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut in_string = false;

    while let Some(character) = chars.next() {
        if in_string {
            plain.push(character);
            in_string = character != '"' || escaped(&plain);
            continue;
        }

        match (character, chars.peek()) {
            ('"', _) => {
                in_string = true;
                plain.push(character);
            }
            ('/', Some('/')) => skip_line(&mut chars),
            ('/', Some('*')) => skip_block(&mut chars),
            _ => plain.push(character),
        }
    }

    let trailing = regex::Regex::new(r",(\s*[}\]])").ok()?;

    serde_json::from_str(&trailing.replace_all(&plain, "$1")).ok()
}

/// The quote at the end of TEXT is escaped (an odd count of backslashes before it).
fn escaped(text: &str) -> bool {
    text[..text.len() - 1]
        .chars()
        .rev()
        .take_while(|character| *character == '\\')
        .count()
        % 2
        == 1
}

fn skip_line(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    for character in chars.by_ref() {
        if character == '\n' {
            return;
        }
    }
}

fn skip_block(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    let mut last = ' ';

    for character in chars.by_ref() {
        if last == '*' && character == '/' {
            return;
        }

        last = character;
    }
}

/// The tag of a Dockerfile build: the hash of its text and of the files it copies from CONTEXT (a changed one: a new
/// build). A copied dir or pattern: the context's path.
/// shortcut: a change inside a copied dir builds 0 new image, until a repo copies more than its lock files
pub(crate) fn build_tag(dockerfile: &str, context: &Path) -> String {
    let copied = dockerfile
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|words| {
            words
                .first()
                .is_some_and(|word| ["COPY", "ADD"].iter().any(|copy| word.eq_ignore_ascii_case(copy)))
        })
        .filter(|words| !words.iter().any(|word| word.starts_with("--from")))
        .flat_map(|words| words[1..words.len().saturating_sub(1).max(1)].to_vec())
        .filter(|word| !word.starts_with("--"));

    let mut bytes = dockerfile.as_bytes().to_vec();

    for source in copied {
        let file = std::fs::read(context.join(source.trim_start_matches('/')));

        bytes.extend(file.unwrap_or_else(|_| context.as_os_str().as_encoded_bytes().to_vec()));
    }

    format!("codehead-dev:{:016x}", fnv(&bytes))
}

/// FNV-1a 64: a stable hash (`DefaultHasher` changes between Rust versions).
pub(crate) fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// ENGINE has IMAGE locally.
pub(crate) fn has_image(engine: &Path, image: &str) -> bool {
    Command::new(engine)
        .args(["image", "inspect", image])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// An image build's deadline.
const BUILD_MAX: std::time::Duration = std::time::Duration::from_mins(30);

/// The image of SOURCE, built when a Dockerfile's tag is missing (blocks). Err: the build's output.
pub(crate) fn prepare(engine: &Path, source: &Source) -> Result<String, String> {
    let (file, context) = match source {
        Source::Image(image) | Source::Default(image) => return Ok(image.clone()),
        Source::Dockerfile { file, context } => (file, context),
    };

    let text = std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let tag = build_tag(&text, context);
    if has_image(engine, &tag) {
        return Ok(tag);
    }

    let mut command = Command::new(engine);

    command
        .arg("build")
        .arg("--file")
        .arg(file)
        .args(["--tag", &tag])
        .arg(context);

    // a build that hangs (a stalled registry) never holds the thread's setup for good
    let out = crate::infra::process::run(command, None, BUILD_MAX)
        .map_err(|error| format!("{}: {error}", engine.display()))?;
    if out.timed_out {
        return Err(format!("image build: stopped after {} min", BUILD_MAX.as_secs() / 60));
    }

    if out.success() {
        Ok(tag)
    } else {
        Err(String::from_utf8_lossy(&out.stderr).into_owned())
    }
}

/// The image to use now, 0 build: the setup snapshot, else SOURCE's. None: a Dockerfile not built yet.
pub(crate) fn image_now(engine: &Path, source: &Source, snapshot: Option<&str>) -> Option<String> {
    if let Some(tag) = snapshot.filter(|tag| has_image(engine, tag)) {
        return Some(tag.to_string());
    }

    match source {
        Source::Image(image) | Source::Default(image) => Some(image.clone()),
        Source::Dockerfile { file, context } => {
            let tag = build_tag(&std::fs::read_to_string(file).ok()?, context);

            has_image(engine, &tag).then_some(tag)
        }
    }
}

/// The files a script wrote as the image's user (root): the owner's again, by the uid WORKTREE has in there.
fn give_back(engine: &Path, image: &str, worktree: &Path) {
    let _ = Command::new(engine)
        .args(["run", "--rm", "--user", "0:0", "--network", "none", "--volume"])
        .arg(format!("{0}:{0}", worktree.display()))
        .args(["--entrypoint", "/bin/sh", image, "-c"])
        .args([r#"chown -Rh "$(stat -c %u:%g "$1")" "$1""#, "sh"])
        .arg(worktree)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Runs a setup script in a container of IMAGE; COMMIT: the tag `docker commit` saves it to. Ok / Err: the output.
pub(crate) fn run_script(
    engine: &Path,
    image: &str,
    commit: Option<&str>,
    script: (&[String], &Path),
    env: &[(String, String)],
) -> Result<String, String> {
    let (argv, worktree) = script;
    let name = format!(
        "codehead-setup-{}-{}",
        std::process::id(),
        fnv(worktree.as_os_str().as_encoded_bytes())
    );
    let mut command = Command::new(engine);

    command
        .args(["run", "--name", &name, "--network", "bridge", "--workdir"])
        .arg(worktree)
        .arg("--volume")
        .arg(format!("{0}:{0}", worktree.display()));

    for (key, value) in env {
        command.arg("--env").arg(format!("{key}={value}"));
    }

    command.arg(image).args(argv);

    // a script that hangs never holds the thread's setup for good
    let out = crate::infra::process::run(command, None, BUILD_MAX)?;
    let mut text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    if out.timed_out {
        let _ = write!(text, "\nstopped after {} min", BUILD_MAX.as_secs() / 60);
    }

    give_back(engine, image, worktree);

    let committed = out.success()
        && commit.is_none_or(|tag| {
            Command::new(engine)
                .args(["commit", &name, tag])
                .stdout(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
        });

    let _ = Command::new(engine)
        .args(["rm", "-f", &name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    if committed { Ok(text) } else { Err(text) }
}

#[cfg(test)]
#[path = "sandbox_container_tests.rs"]
mod tests;
