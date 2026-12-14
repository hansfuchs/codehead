//! Side jobs: codehead's own model calls (review, classify, commit drafts, handoff documents,
//! workers). Each job has its setting (`Spec`); unset, the 1st installed harness runs it on its
//! cheapest model. Runners: Claude Code (`claude -p`), Codex (`codex exec`), every other harness
//! over a 1-shot ACP session, and OpenAI-compatible servers over HTTP (Ollama, LM Studio, vLLM,
//! llama.cpp): 0 harness needed.

mod acp;
mod api;
mod check;
mod cli;
mod spec;

use std::path::Path;

use serde_json::Value;

pub(crate) use check::run;
pub(crate) use spec::{Spec, parse, space_refusal};

use crate::engine::harnesses::{self, Drive};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Review,
    Classify,
    Commit,
    /// Handoff documents, compact summaries, reads of earlier threads.
    Handoff,
    /// The `workers` MCP tool: read-only research with file citations.
    Workers,
}

impl Job {
    /// Its setting's key.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Review => "review",
            Self::Classify => "classify",
            Self::Commit => "commit",
            Self::Handoff => "handoff",
            Self::Workers => "workers",
        }
    }
}

/// Most time a side job gets, on every runner.
const TIMEOUT: std::time::Duration = std::time::Duration::from_mins(10);

/// Who runs a side job.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Runner {
    /// A harness's CLI; MODEL None: the harness's default; COMMAND: an agent's own ACP command;
    /// ACCOUNT: the agent's subscription account (`engine::accounts`).
    Harness {
        harness: String,
        model: Option<String>,
        command: Option<String>,
        account: Option<String>,
        label: String,
    },
    Api {
        endpoint: String,
        model: String,
    },
}

impl Runner {
    /// Its name in the UI: `amon`, `codex/gpt-5-mini`, `api:qwen3-coder`.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Harness { label, .. } => label.clone(),
            Self::Api { model, .. } => format!("api:{model}"),
        }
    }

    /// It reads files itself (the harnesses do; an HTTP endpoint sees the prompt only).
    pub(crate) fn has_tools(&self) -> bool {
        matches!(self, Self::Harness { .. })
    }
}

/// 1 call: SYSTEM + PROMPT in DIR. SCHEMA: the answer is 1 JSON object of that schema. TOOLS:
/// the runner may read files (read-only in every case).
pub(crate) struct Ask<'a> {
    pub dir: &'a Path,
    pub system: &'a str,
    pub prompt: &'a str,
    pub schema: Option<&'a Value>,
    pub tools: bool,
}

/// TEXT: the answer; DATA: its JSON object (with a schema).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Answer {
    pub text: String,
    pub data: Option<Value>,
}

/// The runner of JOB: its setting, else the default. Ok(None): `off`.
pub(crate) fn runner(job: Job) -> Result<Option<Runner>, String> {
    let setting = crate::infra::config::side_job(job.key()).unwrap_or_default();
    let spec = parse(&setting).map_err(|error| format!("{}: {error}", job.key()))?;

    let fix = if job == Job::Workers {
        "install a harness (workers read files) or set workers = off"
    } else {
        "set it to api:ollama:<model>"
    };

    resolve(&spec).map_err(|error| format!("{}: {}", job.key(), error.replace(NO_RUNNER_FIX, fix)))
}

/// `runner` of JOB for THREAD (an id; empty: 0 thread): unset, the thread's lead agent runs it
/// (its harness, its account); a harness runner of the lead agent's harness with 0 account signs
/// in to the lead agent's account. A thread's side jobs bill where its agents bill: in a space,
/// on its subscriptions only (unset and 0 lead: the 1st installed harness with 1 there).
pub(crate) fn runner_for(job: Job, thread: &str) -> Result<Option<Runner>, String> {
    let thread = (!thread.is_empty())
        .then(|| crate::engine::store::load(thread))
        .flatten();
    let space = crate::domain::spaces::find(thread.as_ref().and_then(|thread| thread.space.as_deref()))
        .map_err(|error| format!("{}: {error}", job.key()))?;
    let lead = lead_agent(thread.as_ref(), space.as_ref()).map_err(|error| format!("{}: {error}", job.key()))?;
    let setting = crate::infra::config::side_job(job.key()).unwrap_or_default();
    let unset = matches!(parse(&setting), Ok(Spec::Default));
    if let (true, Some(lead)) = (unset, &lead) {
        return Ok(Some(agent_runner(lead)));
    }

    let Some(space) = space else {
        return Ok(runner(job)?.map(|runner| runner.on_account_of(lead.as_ref())));
    };

    let named = match parse(&setting) {
        Ok(Spec::Agent(name)) => crate::engine::roster::get(&name),
        _ => None,
    };

    space_refusal(&setting, &space.id, &crate::domain::spaces::all(), named.as_ref())
        .map_err(|error| format!("{}: {error}", job.key()))?;

    let runner = if unset {
        Some(space_runner(&space).map_err(|error| format!("{}: {error}", job.key()))?)
    } else {
        runner(job)?
    };

    runner
        .map(|runner| runner.on_account_of(lead.as_ref()).in_space(&space))
        .transpose()
        .map_err(|error| format!("{}: {error}", job.key()))
}

/// The 1st agent of THREAD, in the roster, on its login in SPACE (`accounts::login_for`).
fn lead_agent(
    thread: Option<&crate::engine::store::Thread>,
    space: Option<&crate::domain::spaces::Space>,
) -> Result<Option<crate::engine::roster::Agent>, String> {
    let Some(mut lead) = thread
        .and_then(|thread| thread.agents.first())
        .and_then(|name| crate::engine::roster::get(name))
    else {
        return Ok(None);
    };

    lead.account = crate::engine::accounts::login_for(&lead, space)?;

    Ok(Some(lead))
}

/// The 1st installed harness with a subscription in SPACE. Its error: 0 such harness, the job
/// skipped (never on the default login).
fn space_runner(space: &crate::domain::spaces::Space) -> Result<Runner, String> {
    let name = &space.name;

    harnesses::installed()
        .iter()
        .filter(|harness| crate::engine::accounts::provider(harness.name).is_some())
        .find_map(|harness| harness_runner(harness.name, None, None).in_space(space).ok())
        .ok_or_else(|| format!("0 installed harness with a subscription in space {name}: settings › spaces › {name}"))
}

impl Runner {
    /// A harness runner on its login in SPACE (`accounts::in_space`).
    fn in_space(mut self, space: &crate::domain::spaces::Space) -> Result<Self, String> {
        if let Self::Harness { harness, account, .. } = &mut self {
            *account = crate::engine::accounts::in_space(harness, account.as_deref(), space)?;
        }

        Ok(self)
    }

    /// A runner of LEAD's harness with 0 account: on LEAD's account.
    fn on_account_of(mut self, lead: Option<&crate::engine::roster::Agent>) -> Self {
        let Some(lead) = lead else {
            return self;
        };

        let lead_harness = lead.harness.split('/').next().unwrap_or_default();

        if let Self::Harness { harness, account, .. } = &mut self
            && account.is_none()
            && harness == lead_harness
        {
            account.clone_from(&lead.account);
        }

        self
    }
}

/// The fix in the error of an unset job with 0 harness (`runner` names it per job).
const NO_RUNNER_FIX: &str = "<fix>";

/// The runner of SPEC. Ok(None): `off`.
pub(crate) fn resolve(spec: &Spec) -> Result<Option<Runner>, String> {
    match spec {
        Spec::Off => Ok(None),
        Spec::Api { endpoint, model } => Ok(Some(Runner::Api {
            endpoint: endpoint.clone(),
            model: model.clone(),
        })),
        Spec::Harness { name, model } => Ok(Some(harness_runner(name, model.clone(), None))),
        Spec::Agent(name) => {
            let agent = crate::engine::roster::get(name).ok_or_else(|| format!("0 agent {name}"))?;

            Ok(Some(agent_runner(&agent)))
        }
        Spec::Default => default_runner().map(Some),
    }
}

/// The 1st installed harness on its cheapest model.
fn default_runner() -> Result<Runner, String> {
    harnesses::installed()
        .first()
        .map(|harness| harness_runner(harness.name, None, None))
        .ok_or_else(|| format!("0 harness on PATH: {NO_RUNNER_FIX}"))
}

/// AGENT's harness on its cheapest model (not the agent's own), with the agent's ACP command.
fn agent_runner(agent: &crate::engine::roster::Agent) -> Runner {
    let harness = agent.harness.split('/').next().unwrap_or_default();
    let own = agent
        .model
        .clone()
        .filter(|model| !model.is_empty() && model != "default");

    harness_runner(harness, None, Some(agent)).with_fallback_model(own)
}

/// A runner on HARNESS; AGENT: its ACP command, its account, its name as the label.
fn harness_runner(harness: &str, model: Option<String>, agent: Option<&crate::engine::roster::Agent>) -> Runner {
    let model = model.or_else(|| cheapest(harness));

    let label = match (agent, &model) {
        (Some(agent), _) => agent.name.clone(),
        (None, Some(model)) => format!("{harness}/{model}"),
        (None, None) => harness.to_string(),
    };

    Runner::Harness {
        harness: harness.to_string(),
        model,
        command: agent.and_then(|agent| agent.command.clone()),
        account: agent.and_then(|agent| agent.account.clone()),
        label,
    }
}

impl Runner {
    /// MODEL when 0 cheap model of the harness is known.
    fn with_fallback_model(mut self, fallback: Option<String>) -> Self {
        if let Self::Harness { model, .. } = &mut self
            && model.is_none()
        {
            *model = fallback;
        }

        self
    }
}

/// Words of cheap model ids, in order of preference.
const CHEAP: [&str; 7] = ["haiku", "mini", "flash", "nano", "lite", "small", "fast"];

/// The cheapest model of HARNESS: `harness.<name>.side`, else (Claude) haiku, else the 1st cached
/// model (`infra::models`) with a cheap word in its id. None: the harness's default.
pub(crate) fn cheapest(harness: &str) -> Option<String> {
    if let Some(model) = crate::infra::config::side_model(harness) {
        return Some(model);
    }

    let cached = crate::infra::models::load().remove(harness)?;

    CHEAP.iter().find_map(|word| {
        cached
            .models
            .iter()
            .find(|model| model.id.to_lowercase().contains(word))
            .map(|model| model.id.clone())
    })
}

/// The harness of a side job, the account it signs in to (None: the harness's own login).
#[derive(Clone, Copy)]
pub(super) struct Login<'a> {
    harness: &'a harnesses::Harness,
    account: Option<&'a str>,
}

/// BIN of LOGIN's harness for a side job in DIR, in the side jobs' sandbox (`for_side_job`).
/// Err: the sandbox is on, but 0 OS sandbox here: never unsandboxed in a checkout the agent
/// wrote. Or: the account has 0 login (never the harness's own in its place).
fn command(
    login: Login,
    bin: &str,
    dir: &Path,
    writes: &[std::path::PathBuf],
) -> Result<std::process::Command, String> {
    let exe = crate::engine::build::agent_exe();
    let Login { harness, account } = login;

    let confined = crate::engine::sandbox::for_side_job(dir, harness, account, writes)?;

    let mut command = match &confined {
        None => std::process::Command::new(bin),
        Some((backend, policy)) => crate::infra::sandbox::command(backend, policy, bin, dir, &exe),
    };

    // the sandbox hides the keychain login (Claude Code: "Not logged in"): the stored token, as
    // for the agents (`harness_spawn`)
    crate::engine::accounts::apply(&mut command, harness.name, account, confined.is_some())?;

    Ok(command)
}

/// The answer of RUNNER to ASK (blocking: seconds to minutes).
pub(crate) fn ask(runner: &Runner, ask: &Ask) -> Result<Answer, String> {
    let label = runner.label();

    let text = match runner {
        Runner::Api { endpoint, model } => api::ask(endpoint, model, ask),
        Runner::Harness {
            harness,
            model,
            command,
            account,
            ..
        } => {
            let known = harnesses::get(harness).ok_or_else(|| format!("unknown harness {harness}"))?;
            let login = Login {
                harness: known,
                account: account.as_deref(),
            };

            match (&known.drive, command) {
                (Drive::Claude, _) => {
                    return cli::claude(login, model.as_deref(), ask).map_err(|error| format!("{label}: {error}"));
                }
                (Drive::Codex, None) if harnesses::acp_command(known, None).is_none() => {
                    cli::codex(login, model.as_deref(), ask)
                }
                _ => {
                    let command = harnesses::acp_command(known, command.as_deref())
                        .ok_or_else(|| format!("{harness}: 0 ACP command"))?;

                    acp::ask(login, &command, model.as_deref(), ask)
                }
            }
        }
    }
    .map_err(|error| format!("{label}: {error}"))?;

    answer(text, ask.schema.is_some()).map_err(|error| format!("{label}: {error}"))
}

/// TEXT as the answer; STRUCTURED: its JSON object goes into `data`.
fn answer(text: String, structured: bool) -> Result<Answer, String> {
    if text.trim().is_empty() {
        return Err("0 answer".into());
    }

    let data = if structured {
        Some(json_object(&text).ok_or("0 JSON object in the answer")?)
    } else {
        None
    };

    Ok(Answer { text, data })
}

/// The 1st JSON object of TEXT: plain, in a code fence, or between notes.
pub(crate) fn json_object(text: &str) -> Option<Value> {
    let trimmed = text.trim();
    if let Ok(value @ Value::Object(_)) = serde_json::from_str::<Value>(trimmed) {
        return Some(value);
    }

    let start = trimmed.find('{')?;
    let end = trimmed.rfind('}')?;

    (start < end)
        .then(|| serde_json::from_str::<Value>(&trimmed[start..=end]).ok())
        .flatten()
        .filter(Value::is_object)
}

/// The prompt for a runner without a schema option: PROMPT, then the output rule.
pub(crate) fn with_schema(prompt: &str, schema: Option<&Value>) -> String {
    match schema {
        Some(schema) => format!(
            "{prompt}\n\nOutput only 1 JSON object that matches this JSON schema: 0 fences, 0 other text.\n{schema}"
        ),
        None => prompt.to_string(),
    }
}

#[cfg(test)]
#[path = "side_jobs_tests.rs"]
mod tests;
