use serde_json::Value;
/// A subagent of an agent on the thread.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Sub {
    pub id: String,
    /// Its master: the agent on the thread.
    pub master: String,
    /// The subagent that started it (None: the master).
    pub parent: Option<String>,
    pub description: String,
    pub agent_type: String,
    pub background: bool,
    pub prompt: String,
    pub start: u64,
    /// Claude Code: its transcript, its task id.
    pub transcript: String,
    pub task: String,
    /// None: running; else `done`, `failed`, `stopped`, `lost`.
    pub state: Option<String>,
    pub result: String,
    pub end: u64,
    /// A rerun: its master resumed it after an earlier end (that run: an earlier `Sub`, same id).
    pub resumed: bool,
}

impl Sub {
    pub(crate) fn running(&self) -> bool {
        self.state.is_none()
    }
}

/// The tool of the view's own ask after a spawn refused for 0 subscription in the thread's
/// space: its options add 1, or sign 1 in.
pub(crate) const SPACE_TOOL: &str = "SpaceSubscription";

/// An open question or permission request.
#[derive(Clone, Debug)]
pub(crate) struct Ask {
    pub id: String,
    pub agent: String,
    pub tool: String,
    pub input: Value,
    /// When it came.
    pub ts: u64,
}

impl Ask {
    /// `AskUserQuestion`: its questions (text, header, options (label, description), multi).
    pub(crate) fn questions(&self) -> Vec<Question> {
        if self.tool != "AskUserQuestion" {
            return Vec::new();
        }

        self.input["questions"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|question| {
                let text = |key: &str| question[key].as_str().unwrap_or_default().to_string();

                let opts = question_options(question);

                (
                    text("question"),
                    text("header"),
                    opts,
                    question["multiSelect"].as_bool().unwrap_or(false),
                )
            })
            .collect()
    }

    /// An ACP agent's own choices: (option id, label, kind).
    pub(crate) fn options(&self) -> Vec<(String, String, String)> {
        self.input["_options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|option| {
                let text = |key: &str| option[key].as_str().unwrap_or_default().to_string();

                (text("id"), text("name"), text("kind"))
            })
            .collect()
    }

    /// What a permission request asks, in 1 line.
    pub(crate) fn summary(&self) -> String {
        if self.tool == "ExitPlanMode" {
            return "leave plan mode and start on the plan".into();
        }

        // a sequence's wait, the space's subscription ask: its question
        if self.tool == crate::engine::sequences::run::WAIT_TOOL || self.tool == SPACE_TOOL {
            return self.input["question"].as_str().unwrap_or_default().to_string();
        }

        format!("{} {}", self.tool, call_summary(&self.tool, &self.input))
    }
}

/// How the stream shows the agents' thoughts (setting `thoughts`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Thoughts {
    /// 0 rows.
    #[default]
    Hidden,
    /// A folded row each (a click / ctrl+. → t opens it); in a run: a count, open with the run.
    Folded,
    /// Their full text, always.
    Open,
}

impl Thoughts {
    pub(crate) fn parse(text: &str) -> Option<Thoughts> {
        match text.trim() {
            "hidden" => Some(Thoughts::Hidden),
            "folded" => Some(Thoughts::Folded),
            "open" => Some(Thoughts::Open),
            _ => None,
        }
    }
}

/// How the stream draws messages (setting `messages`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    /// hell's: an agent's turn in a box (name, time in its top border), the owner's
    /// messages in a bubble on the right.
    #[default]
    Bubbles,
    /// A name badge, then the text behind a bar in the agent's color.
    Lines,
}

impl Look {
    pub(crate) fn parse(text: &str) -> Option<Look> {
        match text.trim() {
            "bubbles" => Some(Look::Bubbles),
            "lines" => Some(Look::Lines),
            _ => None,
        }
    }
}

fn local_time(ts: u64) -> libc::tm {
    let secs = (ts / 1000) as libc::time_t;

    // SAFETY: localtime_r writes only into TM.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };

    unsafe { libc::localtime_r(&raw const secs, &raw mut tm) };
    tm
}

pub(crate) fn clock(ts: u64) -> String {
    let time = local_time(ts);

    format!("{:02}:{:02}", time.tm_hour, time.tm_min)
}

/// The local calendar day of TS.
pub(crate) fn day(ts: u64) -> (i32, i32) {
    let time = local_time(ts);

    (time.tm_year, time.tm_yday)
}

pub(crate) fn weekday(ts: u64) -> &'static str {
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];

    DAYS[local_time(ts).tm_wday as usize % 7]
}

/// 1 line of what a call does: the command, the file, the pattern.
pub(crate) fn call_summary(name: &str, input: &Value) -> String {
    let text = |key: &str| input[key].as_str().map(String::from);

    let summary = match name {
        "Bash" => text("description").or_else(|| text("command")),
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => text("file_path")
            .or_else(|| text("notebook_path"))
            .map(|path| short_path(&path)),
        "Grep" | "Glob" => text("pattern"),
        "WebFetch" => text("url"),
        "WebSearch" => text("query"),
        "Task" | "Agent" => text("description"),
        "TodoWrite" => Some("todos".into()),
        _ if name.ends_with("codehead__thread") && text("op").as_deref() == Some("title") => {
            text("title").map(|title| match text("branch") {
                Some(branch) => format!("{title} · {branch}"),
                None => title,
            })
        }
        _ if name.ends_with("codehead__thread") => text("state"),
        _ if name.starts_with("mcp__codehead__send") => Some(format!(
            "→ {}",
            match &input["to"] {
                Value::Array(names) => names.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
                recipient => recipient.as_str().unwrap_or_default().to_string(),
            }
        )),
        _ => input
            .as_object()
            .and_then(|fields| fields.values().find_map(|field| field.as_str().map(String::from))),
    };

    summary
        .unwrap_or_default()
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(120)
        .collect()
}

fn short_path(path: &str) -> String {
    let cwd = std::env::current_dir().map_or_default(|dir| dir.display().to_string() + "/");

    path.strip_prefix(&cwd).unwrap_or(path).to_string()
}

/// `needs harness: claude (Artifact tool)` in an agent's text: (harness, what for). The agents'
/// handoff rule asks for this line when 0 agent on the thread can do a step.
pub(crate) fn needs_harness(text: &str) -> Option<(String, String)> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    let captures = RE
        .get_or_init(|| {
            regex::Regex::new(r"(?i)\bneeds harness:\s*`?([a-z][a-z0-9_-]*)`?(?:\s*\(([^)]*)\))?").expect("valid regex")
        })
        .captures(text)?;

    Some((
        captures[1].to_ascii_lowercase(),
        captures.get(2).map_or("", |reason| reason.as_str()).trim().to_string(),
    ))
}

/// A usage or rate limit in an error text.
pub(crate) fn usage_limit(msg: &str) -> bool {
    let msg = msg.to_ascii_lowercase();

    [
        "hit your",
        "usage limit",
        "rate limit",
        "rate_limit",
        "quota exceeded",
        "too many requests",
    ]
    .iter()
    .any(|needle| msg.contains(needle))
}

pub(crate) const ATTACHMENTS: &str = "Attachments (read these files):";

/// A file attached to a prompt: its marker in the body (`[Image #1]`), its path.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Attachment {
    pub marker: Option<String>,
    pub path: String,
}

impl Attachment {
    /// 1 line under ATTACHMENTS: `[Image #1]: /p` (since the marker map), `/p` (older thread
    /// messages: a clipboard image's marker from its name `image-N.png`).
    fn parse(line: &str) -> Attachment {
        if line.starts_with('[')
            && let Some((marker, path)) = line.split_once("]: ")
        {
            return Attachment {
                marker: Some(format!("{marker}]")),
                path: path.trim().to_string(),
            };
        }

        let name = line.rsplit('/').next().unwrap_or(line);
        let number = name
            .strip_prefix("image-")
            .and_then(|stem| stem.strip_suffix(".png"))
            .filter(|number| number.parse::<usize>().is_ok());

        Attachment {
            marker: number.map(|number| format!("[Image #{number}]")),
            path: line.to_string(),
        }
    }

    /// The file name.
    pub(crate) fn name(&self) -> &str {
        self.path.rsplit('/').next().unwrap_or(&self.path)
    }
}

/// Prompt TEXT → (its body, the files attached under ATTACHMENTS).
pub(crate) fn attachments(text: &str) -> (&str, Vec<Attachment>) {
    match text.rfind(ATTACHMENTS) {
        Some(i) => (
            &text[..i],
            text[i + ATTACHMENTS.len()..]
                .lines()
                .map(|line| line.trim().trim_start_matches("- "))
                .filter(|line| !line.is_empty())
                .map(Attachment::parse)
                .collect(),
        ),
        None => (text, Vec::new()),
    }
}

type QuestionOption = (String, String);
type Question = (String, String, Vec<QuestionOption>, bool);

fn question_options(question: &Value) -> Vec<QuestionOption> {
    question["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|option| {
            (
                option["label"].as_str().unwrap_or_default().to_string(),
                option["description"].as_str().unwrap_or_default().to_string(),
            )
        })
        .collect()
}
