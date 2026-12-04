use super::{
    BufRead, BufReader, ClaudeStream, Command, Out, Parser, Sender, Session, Spec, Stdio, Value, carry_transcript,
    json, report_mcp_errors,
};

/// JSON lines of READER → HANDLE until READER ends or HANDLE says stop (false). Bytes, not
/// text: a line with invalid UTF-8 is skipped, the reader goes on.
pub(crate) fn json_lines(reader: impl std::io::Read, mut handle: impl FnMut(Value) -> bool) {
    let mut buffered = BufReader::new(reader);
    let mut buf = Vec::new();

    loop {
        buf.clear();

        match buffered.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }

        let Ok(value) = serde_json::from_slice::<Value>(&buf) else {
            continue;
        };

        if !handle(value) {
            return;
        }
    }
}
/// The host token of SPEC's agent (`engine::auth`); empty: the keys dir failed (its host then
/// refuses the agent's ops).
fn token_of(spec: &Spec) -> String {
    crate::engine::auth::agent_token(spec.thread, &spec.agent.name).unwrap_or_default()
}

/// The shims beside the build binary EXE (`engine::build`); 0 build dir: the current build's.
fn shims_of(exe: &std::path::Path) -> std::path::PathBuf {
    match exe.parent() {
        Some(dir) if dir.join("git").exists() => dir.to_path_buf(),
        _ => crate::engine::build::current().map_or_else(crate::engine::build::root, |build| build.dir),
    }
}

/// SPEC's agent's own temp dir in the host's (0700, the owner's): `codehead-<thread>-<agent>`.
/// The `codehead` in its name keeps its sockets out of the hidden ones (`session_sockets`).
/// None: it can not be made, or another user owns it.
pub(crate) fn private_temp(spec: &Spec) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    let name: String = format!("codehead-{}-{}", spec.thread, spec.agent.name)
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || letter == '_' {
                letter
            } else {
                '-'
            }
        })
        .collect();

    // temp dir: the agent's own, in the shared one its sandbox writes anyway (`host_temp` is
    // hidden from it); the owner check below refuses a dir another user planted
    let dir = std::env::temp_dir().join(name);

    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)
        .ok()?;

    let meta = std::fs::symlink_metadata(&dir).ok()?;

    // SAFETY: getuid(2) only reads the process's user id
    let uid = unsafe { libc::getuid() };

    (meta.is_dir() && meta.uid() == uid).then_some(dir)
}

/// HARNESS's login hidden in its sandbox (CONFINED) with 0 token: the hint in AGENT's log.
fn report_missing_login(confined: bool, harness: &str, tx: &Sender<(String, Out)>, agent: &str) {
    if let Some(message) = confined.then(|| crate::engine::logins::missing(harness)).flatten() {
        let _ = tx.send((
            agent.to_string(),
            Out::Event(crate::engine::store::Kind::Error { message }),
        ));
    }
}

/// Spawn options of a harness process: its own process group (a kill reaches its children), in
/// the thread's OS sandbox when on (`engine::sandbox`); the policy, if so.
pub(crate) fn harness_command(
    bin: &str,
    spec: &Spec,
    harness: &crate::engine::harnesses::Harness,
) -> (Command, Option<crate::infra::sandbox::Policy>) {
    use std::os::unix::process::CommandExt;
    let confined = crate::engine::sandbox::of(spec, harness);

    let mut command = match &confined {
        Some((backend, policy)) => crate::infra::sandbox::command(backend, policy, bin, spec.dir, spec.exe),
        None => Command::new(bin),
    };

    command
        .current_dir(spec.dir)
        .env("CODEHEAD_THREAD", spec.thread)
        .env("CODEHEAD_AGENT", &spec.agent.name)
        // the host takes the agent ops from this token only, under this agent's name; Claude
        // Code's MCP servers get it from this env (0 token on a command line)
        .env(crate::engine::auth::TOKEN_VAR, token_of(spec))
        .env(crate::engine::HOST_RUN_VAR, crate::engine::run_dir())
        // `git` through the shims of the host's build: 1 push per checkout at a time
        // (crate::infra::pushlock)
        .env("PATH", crate::infra::pushlock::path_with_shims(&shims_of(spec.exe)))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);

    // in its own PID namespace each harness gets the same pids: per-pid names in a shared /tmp
    // collide (Claude Code's `srt-mux-<pid>-<n>.sock`, a stale one hidden under a mount)
    if confined.is_some()
        && let Some(temp) = private_temp(spec)
    {
        command.env("TMPDIR", temp);
    }

    // a keychain login stays hidden in the sandbox: the stored token instead
    if confined.is_some() {
        crate::engine::logins::apply(&mut command, harness.name);
    }

    if let Some(home) = crate::infra::config::home_repo() {
        command.env("CODEHEAD_HOME_REPO", home);
    }

    // the agent's own git: the owner's config, not codehead's guards (`infra::git`)
    match crate::infra::git::owner_parameters() {
        Some(own) => command.env("GIT_CONFIG_PARAMETERS", own),
        None => command.env_remove("GIT_CONFIG_PARAMETERS"),
    };

    command.env_remove("GIT_NO_REPLACE_OBJECTS");
    command.env_remove("GIT_GRAFT_FILE");

    // Claude Code runs Explore on the main model's tier unless forced: the cheap model reads
    if spec.agent.harness == "claude"
        && let Some(model) = crate::infra::config::harness_opt("claude", "subagent").filter(|model| !model.is_empty())
    {
        command
            .env("CLAUDE_CODE_SUBAGENT_MODEL", model)
            .env("CLAUDE_CODE_SUBAGENT_MODEL_FORCE", "1");
    }

    if let Some(thread) = crate::engine::store::load(spec.thread) {
        if let Some(port) = thread.port {
            command.env("CODEHEAD_PORT", port.to_string());
        }

        // portless: the worktree's label, so its URLs stay fixed
        if crate::infra::portless::active()
            && thread.worktree.is_some()
            && let Some(branch) = &thread.branch
        {
            command.env("PORTLESS_PREFIX", crate::infra::portless::prefix(branch));
        }
    }

    (command, confined.map(|(_, policy)| policy))
}
/// Claude Code's arguments. SERVERS: the agent's codehead MCP servers (`servers::claude_config`),
/// ALLOW: their tool prefixes that run without an ask.
/// NATIVE: the file of Claude Code's own sandbox settings (`native_settings`), when on.
pub(crate) fn args(
    spec: &Spec,
    servers: serde_json::Map<String, Value>,
    allow: &[String],
    native: Option<&std::path::Path>,
) -> Vec<String> {
    let mut all = serde_json::Map::new();

    all.insert(
        "codehead".into(),
        json!({
            "type": "stdio",
            "command": spec.exe.display().to_string(),
            "args": ["mcp"],
            "env": {
                "CODEHEAD_THREAD": spec.thread,
                "CODEHEAD_AGENT": spec.agent.name,
                (crate::engine::HOST_RUN_VAR): crate::engine::run_dir(),
            },
        }),
    );
    all.extend(servers.into_iter().filter(|(key, _)| key != "codehead"));
    let mcp = json!({ "mcpServers": all });
    let mut arguments: Vec<String> = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        // token chunks (`stream_event`): live text before each full message
        "--include-partial-messages",
        "--permission-prompt-tool",
        "stdio",
        "--permission-mode",
        crate::engine::roster::permission_mode(&spec.agent.mode),
        "--name",
        &spec.agent.name,
        "--append-system-prompt",
        spec.system,
        "--mcp-config",
        &mcp.to_string(),
        // codehead's own tools never wait on the owner
        "--allowedTools",
        "mcp__codehead",
    ]
    .map(String::from)
    .to_vec();

    if let Some(settings) = native {
        arguments.extend(["--settings".into(), settings.display().to_string()]);
    }

    append_session_arguments(spec, allow, arguments)
}

/// SETTINGS (Claude Code's own sandbox) in a file of SPEC's thread: its `denyRead` lists every
/// secret found in $HOME, past Linux's 128 KiB limit of 1 argument (E2BIG).
pub(crate) fn native_settings(spec: &Spec, settings: &Value) -> Result<std::path::PathBuf, String> {
    let dir = crate::engine::store::thread_dir(spec.thread);
    let file = dir.join(format!("claude-settings-{}.json", spec.agent.name));

    std::fs::create_dir_all(&dir)
        .and_then(|()| std::fs::write(&file, settings.to_string()))
        .map_err(|error| format!("claude: sandbox settings {}: {error}", file.display()))?;

    Ok(file)
}

fn append_session_arguments(spec: &Spec<'_>, allow: &[String], mut arguments: Vec<String>) -> Vec<String> {
    arguments.extend(allow.iter().cloned());

    // the agent's own model / effort, else the harness tab's
    let own = |value: &Option<String>| value.clone().filter(|value| !value.is_empty() && value != "default");

    if let Some(model) = own(&spec.agent.model).or_else(|| crate::infra::config::harness_opt("claude", "model")) {
        arguments.extend(["--model".into(), model]);
    }

    if let Some(effort) = own(&spec.agent.effort).or_else(|| crate::infra::config::harness_opt("claude", "effort")) {
        arguments.extend(["--effort".into(), effort]);
    }

    if let Some(extra) = crate::infra::config::harness_opt("claude", "args") {
        arguments.extend(crate::engine::harnesses::split(&extra));
    }

    for dir in spec.extra {
        arguments.extend(["--add-dir".into(), dir.display().to_string()]);
    }

    if let Some(session) = spec.resume {
        arguments.extend(["--resume".into(), session.into()]);

        if spec.fork {
            arguments.push("--fork-session".into());
        }
    }

    arguments
}
pub(crate) fn stderr_tail(stderr: std::process::ChildStderr) -> std::sync::Arc<std::sync::Mutex<Vec<String>>> {
    let tail = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let lines = tail.clone();

    std::thread::spawn(move || {
        // bytes: a non-UTF-8 line must not end the reader (a full pipe blocks the harness)
        let mut reader = BufReader::new(stderr);
        let mut buf = Vec::new();

        while matches!(reader.read_until(b'\n', &mut buf), Ok(count) if count > 0) {
            let line = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_string();

            buf.clear();

            append_stderr_line(&lines, line);
        }
    });

    tail
}

/// TAIL once the stderr reader is done: stdout ends first, the last stderr lines (the real
/// error, mostly) come a moment later. Waits until 0 new line for 100 ms, 500 ms at most.
pub(crate) fn settle_tail(tail: &std::sync::Mutex<Vec<String>>) {
    let snapshot = || tail.lock().map_or_default(|lines| (lines.len(), lines.last().cloned()));
    let mut last = snapshot();

    for _ in 0..5 {
        std::thread::sleep(std::time::Duration::from_millis(100));
        let now = snapshot();

        if now == last {
            return;
        }

        last = now;
    }
}

fn append_stderr_line(lines: &std::sync::Arc<std::sync::Mutex<Vec<String>>>, line: String) {
    if let Ok(mut lines) = lines.lock() {
        lines.push(line);
        let count = lines.len();

        if count > 20 {
            lines.drain(..count - 20);
        }
    }
}
/// Start the session; its events go to TX, tagged with the agent's name.
pub(crate) fn spawn(spec: &Spec, tx: Sender<(String, Out)>) -> Result<Session, String> {
    let harness = crate::engine::harnesses::get(&spec.agent.harness)
        .ok_or_else(|| format!("unknown harness {:?}", spec.agent.harness))?;

    match (
        crate::engine::harnesses::acp_command(harness, spec.agent.command.as_deref()),
        &harness.drive,
    ) {
        (Some(cmd), _) => spawn_acp(spec, harness, &cmd, tx),
        (None, crate::engine::harnesses::Drive::Codex) => spawn_codex(spec, harness, tx),
        (None, _) => {
            carry_transcript(spec, &tx);
            spawn_claude(spec, tx)
        }
    }
}
/// The agent's own value of KEY (model, effort), else the harness tab's.
pub(crate) fn own_or_harness(own: Option<&str>, harness: &str, key: &str) -> Option<String> {
    own.filter(|value| !value.is_empty() && *value != "default")
        .map(str::to_owned)
        .or_else(|| crate::infra::config::harness_opt(harness, key))
}
pub(crate) fn spawn_codex(
    spec: &Spec,
    harness: &crate::engine::harnesses::Harness,
    tx: Sender<(String, Out)>,
) -> Result<Session, String> {
    let (mut command, policy) = harness_command("codex", spec, harness);

    let mut child = command.arg("app-server").spawn().map_err(|error| {
        format!(
            "{} (codex app-server): {error}. install: {}",
            harness.label, harness.install
        )
    })?;

    let stdin = child.stdin.take().ok_or("0 stdin")?;
    let stdout = child.stdout.take().ok_or("0 stdout")?;
    let tail = stderr_tail(child.stderr.take().ok_or("0 stderr")?);

    let env = vec![
        ("CODEHEAD_THREAD".to_string(), spec.thread.to_string()),
        ("CODEHEAD_AGENT".to_string(), spec.agent.name.clone()),
        (crate::engine::auth::TOKEN_VAR.to_string(), token_of(spec)),
        (
            crate::engine::HOST_RUN_VAR.to_string(),
            crate::engine::run_dir().display().to_string(),
        ),
    ];
    let bridge = crate::engine::servers::Bridge {
        exe: spec.exe.display().to_string(),
        env: env.clone(),
    };

    // the app server runs every MCP transport
    let (servers, errors) =
        crate::engine::servers::acp_config(&crate::engine::servers::for_agent(spec.agent), &bridge, true, true);

    report_mcp_errors(harness.name, &errors, &tx, &spec.agent.name);
    let setup = crate::engine::codex::Setup {
        cwd: spec.dir.display().to_string(),
        resume: spec.resume.map(String::from),
        fork: spec.fork,
        model: own_or_harness(spec.agent.model.as_deref(), harness.name, "model"),
        effort: own_or_harness(spec.agent.effort.as_deref(), harness.name, "effort"),
        instructions: spec.system.to_string(),
        config: json!({
            "mcp_servers": crate::engine::codex::mcp_config(&spec.exe.display().to_string(), &env, &servers),
            "sandbox_workspace_write": crate::engine::sandbox::codex_workspace(policy.as_ref(), spec.extra),
            "model_auto_compact_token_limit": crate::domain::cache::COMPACT_WINDOW - crate::domain::cache::SUMMARY_ROOM,
        }),
        sandbox: crate::engine::sandbox::codex_sandbox(
            spec.agent,
            crate::engine::store::load(spec.thread).as_ref(),
            policy.is_some(),
        ),
    };

    let conn = crate::engine::codex::start(stdin, stdout, tail, setup, spec.agent.name.clone(), child.id(), tx);

    Ok(Session {
        child,
        driver: Box::new(conn),
    })
}
/// The ACP setup of SPEC's agent on HARNESS.
fn acp_setup(spec: &Spec, harness: &crate::engine::harnesses::Harness) -> crate::engine::acp::Setup {
    crate::engine::acp::Setup {
        cwd: spec.dir.display().to_string(),
        resume: spec.resume.map(String::from),
        fork: spec.fork,
        mode: spec.agent.mode.clone(),
        context: if spec.fork {
            crate::domain::handoff::transcript_since(spec.thread, 0, BRANCH_CONTEXT_MAX, 0)
        } else {
            String::new()
        },
        model: spec
            .agent
            .model
            .clone()
            .filter(|model| !model.is_empty() && model != "default")
            .or_else(|| crate::infra::config::harness_opt(harness.name, "model")),
        mcp: (
            spec.exe.display().to_string(),
            vec!["mcp".into()],
            vec![
                ("CODEHEAD_THREAD".into(), spec.thread.into()),
                ("CODEHEAD_AGENT".into(), spec.agent.name.clone()),
                (crate::engine::auth::TOKEN_VAR.into(), token_of(spec)),
                (
                    crate::engine::HOST_RUN_VAR.into(),
                    crate::engine::run_dir().display().to_string(),
                ),
            ],
        ),
        preamble: spec.system.to_string(),
        harness: harness.name.to_string(),
        servers: crate::engine::servers::for_agent(spec.agent),
        mcp_in_config: false,
    }
}

/// Chars of the thread's log a branched ACP session gets when its agent cannot fork.
const BRANCH_CONTEXT_MAX: usize = 40_000;

pub(crate) fn spawn_acp(
    spec: &Spec,
    harness: &crate::engine::harnesses::Harness,
    cmd: &[String],
    tx: Sender<(String, Out)>,
) -> Result<Session, String> {
    let bin = cmd.first().ok_or("empty ACP command")?;

    let model = own_or_harness(spec.agent.model.as_deref(), harness.name, "model");
    let (mut command, confined) = harness_command(bin, spec, harness);
    let mut setup = acp_setup(spec, harness);

    report_missing_login(confined.is_some(), harness.name, &tx, &spec.agent.name);

    // an OpenCode agent on an endpoint's model (`llamacpp/local-model`): codehead's provider
    // config, the MCP servers in it with `codemode: false` (local models miss Code Mode's calls)
    if harness.name == "opencode" {
        let (servers, _) = crate::engine::acp::mcp_servers(&setup, true, false);
        let file = crate::engine::store::thread_dir(spec.thread).join(format!("opencode-{}.json", spec.agent.name));
        let servers = servers.as_array().cloned().unwrap_or_default();

        if let Some(file) = crate::engine::endpoints::opencode_env(model.as_deref(), &servers, &file) {
            command.env("OPENCODE_CONFIG", file);
            setup.mcp_in_config = true;
        }
    }

    let mut child = command.args(&cmd[1..]).spawn().map_err(|error| {
        format!(
            "{} ({}): {error}. install: {}",
            harness.label,
            cmd.join(" "),
            harness.install
        )
    })?;

    let stdin = child.stdin.take().ok_or("0 stdin")?;
    let stdout = child.stdout.take().ok_or("0 stdout")?;
    let tail = stderr_tail(child.stderr.take().ok_or("0 stderr")?);
    let conn = crate::engine::acp::start(stdin, stdout, tail, setup, spec.agent.name.clone(), child.id(), tx);

    Ok(Session {
        child,
        driver: Box::new(conn),
    })
}
/// How SPEC's Claude Code starts `codehead mcp-bridge`: Claude Code passes its own env (the
/// agent's token) on to stdio servers, so only codehead's entry vars.
fn claude_bridge(spec: &Spec) -> crate::engine::servers::Bridge {
    crate::engine::servers::Bridge {
        exe: spec.exe.display().to_string(),
        env: vec![
            ("CODEHEAD_THREAD".into(), spec.thread.into()),
            ("CODEHEAD_AGENT".into(), spec.agent.name.clone()),
            (
                crate::engine::HOST_RUN_VAR.into(),
                crate::engine::run_dir().display().to_string(),
            ),
        ],
    }
}

pub(crate) fn spawn_claude(spec: &Spec, tx: Sender<(String, Out)>) -> Result<Session, String> {
    let servers = crate::engine::servers::for_agent(spec.agent);
    let allow: Vec<String> = servers
        .iter()
        .filter(|server| server.auto_allow)
        .map(|server| format!("mcp__{}", server.name))
        .collect();
    let (entries, env, errors) = crate::engine::servers::claude_config(&servers, &claude_bridge(spec));

    report_mcp_errors("claude", &errors, &tx, &spec.agent.name);
    let harness = crate::engine::harnesses::get("claude").ok_or("0 claude harness")?;
    let (mut command, policy) = harness_command("claude", spec, harness);

    report_missing_login(policy.is_some(), "claude", &tx, &spec.agent.name);

    let native = policy
        .as_ref()
        .and_then(crate::engine::sandbox::claude_sandbox)
        .map(|settings| native_settings(spec, &settings))
        .transpose()?;
    let mut child = command
        .args(args(spec, entries, &allow, native.as_deref()))
        // secrets of the MCP servers: `${CODEHEAD_MCP_<n>}` in the config, the values here
        .envs(env)
        // Claude Code leaves the Artifact tools out of SDK sessions without this
        .env(
            "CLAUDE_CODE_ARTIFACT",
            std::env::var("CLAUDE_CODE_ARTIFACT").unwrap_or_else(|_| "1".into()),
        )
        // else it compacts at the model's window (1M): the owner's own value wins
        .env(
            "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
            std::env::var("CLAUDE_CODE_AUTO_COMPACT_WINDOW")
                .unwrap_or_else(|_| crate::domain::cache::COMPACT_WINDOW.to_string()),
        )
        .spawn()
        .map_err(|error| format!("claude: {error}"))?;
    let stdin = child.stdin.take().ok_or("claude: 0 stdin")?;
    let stdout = child.stdout.take().ok_or("claude: 0 stdout")?;
    let err_tail = stderr_tail(child.stderr.take().ok_or("claude: 0 stderr")?);
    let name = spec.agent.name.clone();
    let pid = child.id();

    std::thread::spawn(move || {
        let mut parser = Parser::default();
        let mut open = true;

        json_lines(stdout, |value| {
            open = parser
                .line(&value)
                .into_iter()
                .all(|output| tx.send((name.clone(), output)).is_ok());
            open
        });

        if open {
            settle_tail(&err_tail);
            let stderr = err_tail.lock().map_or_default(|lines| lines.join("\n"));
            let _ = tx.send((name, Out::Exit { pid, err: stderr }));
        }
    });

    Ok(Session {
        child,
        driver: Box::new(ClaudeStream(stdin)),
    })
}

pub(crate) fn json_writer(mut stdin: std::process::ChildStdin) -> Sender<String> {
    use std::io::Write as _;
    let (sender, receiver) = std::sync::mpsc::channel::<String>();

    std::thread::spawn(move || {
        let _ = receiver.into_iter().try_for_each(|mut line| {
            line.push('\n');
            stdin.write_all(line.as_bytes()).and_then(|()| stdin.flush())
        });
    });

    sender
}

#[cfg(test)]
#[path = "harness_limits_tests.rs"]
mod limits_tests;
