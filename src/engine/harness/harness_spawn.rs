use super::{
    ClaudeStream, Command, Out, Parser, Sender, Session, Spec, Stdio, Value, carry_transcript, json, json_lines,
    report_mcp_errors, settle_tail, stderr_tail,
};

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
    private_temp_of(spec.thread, &spec.agent.name)
}

/// The agent's stand-in notes go to its private temp dir. In its own PID namespace (CONFINED)
/// each harness gets the same pids: per-pid names in a shared /tmp collide (Claude Code's
/// `srt-mux-<pid>-<n>.sock`, a stale one hidden under a mount): the dir is its TMPDIR too.
fn set_temp(command: &mut Command, spec: &Spec, confined: bool) {
    let Some(temp) = private_temp(spec) else { return };

    command.env(
        crate::infra::stand_in::NOTES_VAR,
        temp.join(crate::engine::effects::RAN_NOTES),
    );

    if confined {
        command.env("TMPDIR", temp);
    }
}

/// The private temp dir of AGENT on THREAD (`private_temp`).
pub(crate) fn private_temp_of(thread: &str, agent: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};

    let name: String = format!("codehead-{thread}-{agent}")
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

/// HARNESS's login hidden in its sandbox (CONFINED) with 0 token: the hint in the log of SPEC's
/// agent. An agent on an account: its account's token near its end, the step that renews it.
fn report_missing_login(confined: bool, harness: &str, tx: &Sender<(String, Out)>, spec: &Spec) {
    let account = spec.agent.account.as_deref();

    let message = match account {
        Some(_) => crate::engine::accounts::renewal(harness, account),
        None if confined => crate::engine::logins::missing(harness),
        None => None,
    };

    if let Some(message) = message {
        let _ = tx.send((
            spec.agent.name.clone(),
            Out::Event(crate::engine::store::Kind::Error { message }),
        ));
    }
}

/// The owner's git config on COMMAND, and Claude Code's subagent model of the harness tab.
fn owner_env(command: &mut Command, spec: &Spec) {
    // the agent's own git: the owner's config, not codehead's guards (`infra::git`)
    match crate::infra::git::owner_parameters() {
        Some(own) => command.env("GIT_CONFIG_PARAMETERS", own),
        None => command.env_remove("GIT_CONFIG_PARAMETERS"),
    };

    command.env_remove("GIT_NO_REPLACE_OBJECTS");
    command.env_remove("GIT_GRAFT_FILE");

    // paradev's (ex Superset) global hooks and PATH wrappers act on these: re-route the login,
    // resume the session in a 2nd process, block tools
    for (name, _) in std::env::vars_os() {
        if paradev_var(&name.to_string_lossy()) {
            command.env_remove(name);
        }
    }

    // Claude Code runs Explore on the main model's tier unless forced: the cheap model reads
    if spec.agent.harness == "claude"
        && let Some(model) = crate::infra::config::harness_opt("claude", "subagent").filter(|model| !model.is_empty())
    {
        command
            .env("CLAUDE_CODE_SUBAGENT_MODEL", model)
            .env("CLAUDE_CODE_SUBAGENT_MODEL_FORCE", "1");
    }
}

/// NAME is a var of a paradev terminal: its hooks and wrappers act only when one is set.
pub(super) fn paradev_var(name: &str) -> bool {
    name.starts_with("SUPERSET_") || name.starts_with("PARADEV_")
}

/// Spawn options of a harness process: its own process group (a kill reaches its children), in
/// the thread's OS sandbox when on (`engine::sandbox`); the policy, if so. Err: the agent's
/// account has 0 login (`engine::accounts`).
pub(crate) fn harness_command(
    bin: &str,
    spec: &Spec,
    harness: &crate::engine::harnesses::Harness,
) -> Result<(Command, Option<crate::infra::sandbox::Policy>), String> {
    use std::os::unix::process::CommandExt;

    // the space's state dir made before the sandbox binds it
    let state = crate::engine::accounts::claude_dir(spec.space, harness.name);

    if let Some(dir) = &state {
        crate::engine::accounts::prepare_claude_dir(dir)?;
    }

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

    set_temp(&mut command, spec, confined.is_some());

    // a keychain login stays hidden in the sandbox: the stored token instead
    crate::engine::accounts::apply(
        &mut command,
        harness.name,
        spec.agent.account.as_deref(),
        confined.is_some(),
    )?;

    if let Some(dir) = state {
        command.env("CLAUDE_CONFIG_DIR", dir);
    }

    // a space's thread never inherits the host's home repo of another space
    if let Some(home) = crate::domain::spaces::home_repo(spec.space) {
        command.env("CODEHEAD_HOME_REPO", home);
    } else if spec.space.is_some() {
        command.env_remove("CODEHEAD_HOME_REPO");
    }

    owner_env(&mut command, spec);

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

    Ok((command, confined.map(|(_, policy)| policy)))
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

/// Claude Code's own settings for SPEC: its sandbox (POLICY), the hook that hands its subagents
/// the code rules. None: 0 of both.
fn claude_settings(spec: &Spec, policy: Option<&crate::infra::sandbox::Policy>) -> Option<Value> {
    let mut settings = policy.and_then(crate::engine::sandbox::claude_sandbox);

    let level = super::lean_code::level_for("claude");

    if level != super::LeanCode::Off {
        settings.get_or_insert_with(|| json!({}))["hooks"] = super::lean_code::subagent_hook(spec.exe, level);
    }

    settings
}

/// SETTINGS (Claude Code's own) in a file of SPEC's thread: its sandbox's `denyRead` lists every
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
    let (mut command, policy) = harness_command("codex", spec, harness)?;

    command.args(crate::engine::accounts::codex_args(spec.agent.account.as_deref()));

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
    let (mut command, confined) = harness_command(bin, spec, harness)?;
    let mut setup = acp_setup(spec, harness);

    report_missing_login(confined.is_some(), harness.name, &tx, spec);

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
    let (mut command, policy) = harness_command("claude", spec, harness)?;

    report_missing_login(policy.is_some(), "claude", &tx, spec);

    let native = claude_settings(spec, policy.as_ref())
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

    let mut stream = ClaudeStream(stdin);

    stream.ask_for_hooks()?;

    Ok(Session {
        child,
        driver: Box::new(stream),
    })
}

#[cfg(test)]
#[path = "harness_limits_tests.rs"]
mod limits_tests;
