//! The container tier (`sandbox = "container"`): each harness in Docker or Podman. The image:
//! the setup snapshot of the repo's base commit when there, else `.devcontainer/` (its `image`,
//! or its Dockerfile built once), else the `container_image` setting. The policy's paths are
//! bind-mounted at the same paths (write: read + write, read: read only, hidden: an empty tmpfs
//! or /dev/null); the harness binary, codehead and the run dir (host sockets) read only.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::{Endpoint, Network, Policy, Rule};

/// The image when the repo names none: a devcontainer base with git, curl, a shell.
pub(crate) const DEFAULT_IMAGE: &str = "mcr.microsoft.com/devcontainers/base:ubuntu";

/// Env vars the harness gets from codehead's environment (`-e NAME`: the value of the docker
/// process, set by the host after this command).
const PASSED: [&str; 31] = [
    "CODEHEAD_THREAD",
    "CODEHEAD_AGENT",
    "CODEHEAD_HOME_REPO",
    "CODEHEAD_PORT",
    "CODEHEAD_RUN",
    "CODEHEAD_HOST_RUN",
    "PORTLESS_PREFIX",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_SUBAGENT_MODEL_FORCE",
    "CLAUDE_CODE_ARTIFACT",
    // the logins the sandbox hides (`engine::logins`)
    "CLAUDE_CODE_OAUTH_TOKEN",
    "AGENT_CLI_CREDENTIAL_STORE",
    "CODEX_HOME",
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

/// The `docker run` arguments of BIN under POLICY in CONTAINER, cwd CWD. EXE: codehead (its dir
/// holds the git and gh shims).
pub(crate) fn args(container: &Container, policy: &Policy, bin: &str, cwd: &Path, exe: &Path) -> Vec<OsString> {
    // never the host's network: its loopback services, its abstract sockets. Through the proxy:
    // 0 network, the proxy through codehead's bridge (as in bwrap)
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

/// The dirs the harness needs from this machine, read only: BIN's real dir, codehead's dir
/// (the shims and the MCP server).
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

/// The devcontainer file of the checkout DIR: `.devcontainer/devcontainer.json`, else
/// `.devcontainer.json`.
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

    // the repo's file names the build context: never outside the checkout (`../..` = $HOME
    // would copy the owner's hidden keys into the image)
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

/// The tag of a Dockerfile build: its content's hash (a changed file: a new build).
pub(crate) fn build_tag(dockerfile: &str) -> String {
    format!("codehead-dev:{:016x}", fnv(dockerfile.as_bytes()))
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

/// The image of SOURCE, built when a Dockerfile's tag is missing (blocking: the host's setup
/// runs it before the 1st turn). Err: the build's output.
pub(crate) fn prepare(engine: &Path, source: &Source) -> Result<String, String> {
    let (file, context) = match source {
        Source::Image(image) | Source::Default(image) => return Ok(image.clone()),
        Source::Dockerfile { file, context } => (file, context),
    };

    let text = std::fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
    let tag = build_tag(&text);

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

/// The image of the checkout DIR now (0 build): the setup snapshot of BASE (a commit) when
/// ENGINE has it, else SOURCE's image or its built tag. None: a Dockerfile 0 build made yet.
pub(crate) fn image_now(engine: &Path, source: &Source, snapshot: Option<&str>) -> Option<String> {
    if let Some(tag) = snapshot.filter(|tag| has_image(engine, tag)) {
        return Some(tag.to_string());
    }

    match source {
        Source::Image(image) | Source::Default(image) => Some(image.clone()),
        Source::Dockerfile { file, .. } => {
            let tag = build_tag(&std::fs::read_to_string(file).ok()?);

            has_image(engine, &tag).then_some(tag)
        }
    }
}

/// A setup script in a container of IMAGE: ARGV in WT (bind-mounted) with ENV; COMMIT: then
/// `docker commit` into that tag (the next thread on the same base commit starts from it).
/// Ok / Err: the output.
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

    let out = command
        .arg(image)
        .args(argv)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    let committed = out.status.success()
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
