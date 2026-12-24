use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::process::{Command, Stdio};
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Watch {
    pub id: String,
    pub agent: String,
    pub harness: String,
    pub description: String,
    pub command: String,
    pub expires: Option<u64>,
    /// The file its harness writes its output to (None: none known, e.g. codex).
    #[serde(default)]
    pub output: Option<String>,
    /// The file its command follows (`tail -f <file>`) or sends its stdout to (`> <file>`).
    #[serde(default)]
    pub target: Option<String>,
    session: String,
}

impl Watch {
    /// Session + task id: 1 watch.
    pub(crate) fn key(&self) -> String {
        format!("{}:{}", self.session, self.id)
    }
}

/// Ends the processes running COMMAND below THREAD's host, never the owner's own. Returns the number ended.
///
/// shortcut: 2 agents of 1 thread with the same command: both end. Give a watch its session's pid when that bites.
pub(crate) fn kill(thread: &str, command: &str) -> usize {
    let Ok(out) = Command::new("ps")
        .args(["-axwwo", "pid=,ppid=,pgid=,command="])
        .stdin(Stdio::null())
        .output()
    else {
        return 0;
    };

    let table = processes(&String::from_utf8_lossy(&out.stdout));
    let pids = agent_processes(&table, command, thread, std::process::id());

    for target in targets(&table, &pids) {
        match target {
            Target::Group(group) => unsafe { libc::killpg(group as i32, libc::SIGTERM) },
            Target::Process(pid) => unsafe { libc::kill(pid as i32, libc::SIGTERM) },
        };
    }

    pids.len()
}

/// 1 signal of `kill`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Target {
    /// A process group: every job of a shell that leads its own (Claude Code's background shell).
    Group(u32),
    Process(u32),
}

/// What ends PIDS: the group a pid leads, else the pid, then its children (shell first, or it runs its next command).
pub(crate) fn targets(table: &[Process], pids: &[u32]) -> Vec<Target> {
    let mut out = Vec::new();

    for &pid in pids {
        if table.iter().any(|process| process.pid == pid && process.group == pid) {
            out.push(Target::Group(pid));
            continue;
        }

        out.push(Target::Process(pid));
        out.extend(
            table
                .iter()
                .filter(|process| process.parent == pid)
                .map(|process| Target::Process(process.pid)),
        );
    }

    out
}

/// 1 row of `ps`.
pub(crate) struct Process {
    pub pid: u32,
    pub parent: u32,
    pub group: u32,
    pub command: String,
}

/// The rows of `ps -o pid=,ppid=,pgid=,command=` output TEXT.
pub(crate) fn processes(text: &str) -> Vec<Process> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let pid = words.next()?.parse().ok()?;
            let parent = words.next()?.parse().ok()?;
            let group = words.next()?.parse().ok()?;

            Some(Process {
                pid,
                parent,
                group,
                command: words.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}

/// The parts of COMMAND a `ps` row shows as they are: it has 1 space for many, and `?` for a tab or a line's end.
fn parts(command: &str) -> Vec<String> {
    command
        .split(['\n', '\r', '\t'])
        .map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|part| !part.is_empty())
        .collect()
}

/// ROW runs all PARTS of a command, in order, and 0 more words after the last (`cargo test` is no `cargo test -p x`).
fn runs(row: &str, parts: &[String]) -> bool {
    let mut rest = row;

    for part in parts {
        let Some((_, after)) = rest.split_once(part.as_str()) else {
            return false;
        };

        rest = after;
    }

    rest.trim_start()
        .chars()
        .next()
        .is_none_or(|next| "'\"\\;&|<>)?".contains(next))
}

/// The pids of TABLE that run COMMAND below THREAD's host. A shell's `eval '…'` holds each `'` of it as `'\''`.
pub(crate) fn agent_processes(table: &[Process], command: &str, thread: &str, me: u32) -> Vec<u32> {
    let plain = parts(command);
    let quoted = parts(&command.replace('\'', r"'\''"));

    // `ls` or `:` is in too many rows
    if plain.iter().all(|part| part.len() < 6) {
        return Vec::new();
    }

    table
        .iter()
        .filter(|process| {
            process.pid != me
                && (runs(&process.command, &plain) || runs(&process.command, &quoted))
                && !process.command.starts_with("ps ")
                && below_host(table, process.pid, thread)
        })
        .map(|process| process.pid)
        .collect()
}

/// PID has THREAD's codehead host among its parents. At most 64 steps: a cycle (a pid reused) never loops.
fn below_host(table: &[Process], pid: u32, thread: &str) -> bool {
    let mut current = pid;

    for _ in 0..64 {
        let Some(process) = table.iter().find(|process| process.pid == current) else {
            return false;
        };
        if is_host(process, thread) {
            return true;
        }

        if process.parent == 0 || process.parent == current {
            return false;
        }

        current = process.parent;
    }

    false
}

fn is_host(process: &Process, thread: &str) -> bool {
    let mut words = process.command.split_whitespace();
    let program = words.next().unwrap_or_default();

    program.rsplit('/').next() == Some("codehead") && words.next() == Some("host") && words.next() == Some(thread)
}

pub(crate) fn task_id(output: &Value) -> Option<String> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();

    if let Some(id) = output
        .get("task_id")
        .or_else(|| output.get("taskId"))
        .and_then(Value::as_str)
    {
        return Some(id.to_string());
    }

    let re = RE.get_or_init(|| regex::Regex::new(r"(?:task |<task_id>|background with ID: )([A-Za-z0-9_-]+)").unwrap());

    re.captures(output.as_str()?).map(|captures| captures[1].to_string())
}

pub(crate) fn parse(rows: &[Value], now: u64) -> Vec<Watch> {
    let mut watches = HashMap::new();

    for row in rows {
        parse_watch(now, &mut watches, row);
    }

    let mut watches: Vec<_> = watches.into_values().collect();

    watches.sort_by(|left, right| (&left.agent, &left.id).cmp(&(&right.agent, &right.id)));
    watches
}

fn parse_watch(now: u64, watches: &mut HashMap<String, Watch>, row: &Value) {
    let content = &row["content"];
    let input = &content["raw_input"];
    let name = content["title"].as_str().unwrap_or_default();
    let session = row["session"].as_str().unwrap_or_default();

    if name == "TaskStop" {
        remove_stopped_task(watches, input, session);

        return;
    }

    let codex = input["type"] == "commandExecution";
    let monitor = name.eq_ignore_ascii_case("monitor") || name.to_ascii_lowercase().ends_with("__monitor");
    let background = input["command"].is_string() && input["run_in_background"] == true;
    if !monitor && !background && !codex {
        return;
    }

    let Some(id) = (if codex {
        input["processId"].as_str().map(str::to_string)
    } else {
        task_id(&content["raw_output"])
    }) else {
        return;
    };

    let key = format!("{session}:{id}");
    let status = content["raw_output"]["status"]
        .as_str()
        .or(row["status"].as_str())
        .or(input["status"].as_str())
        .unwrap_or_default();

    if codex && !["inProgress", "in_progress", "running"].contains(&status) {
        watches.remove(&key);
        return;
    }

    // without a `timeout` a notice ends it; codex sends 0 notice: 30 min at most, else its host stays up for good
    let timeout = millis(&input["timeout_ms"])
        .or_else(|| background.then(|| millis(&input["timeout"])).flatten())
        .or((monitor || codex).then_some(1_800_000))
        .filter(|_| input["persistent"].as_bool() != Some(true));
    let expires = timeout.map(|timeout| row["at"].as_u64().unwrap_or(now).saturating_add(timeout));
    if expires.is_some_and(|expires| expires <= now) {
        return;
    }

    let command = input["command"].as_str().unwrap_or_default().to_string();

    watches.insert(
        key,
        Watch {
            id,
            agent: row["agent"].as_str().unwrap_or("agent").into(),
            harness: row["harness"].as_str().unwrap_or("unknown").into(),
            description: description(input, &command),
            command,
            expires,
            output: content["raw_output"]
                .as_str()
                .and_then(super::monitor_output::named_output),
            target: None,
            session: session.into(),
        },
    );
}

/// Milliseconds in VALUE: a number, or a number as text (`"600000"`: some calls send one).
fn millis(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_str()?.trim().parse().ok())
}

/// What the watch of INPUT is for: its description, else the 1st line of COMMAND.
fn description(input: &Value, command: &str) -> String {
    input["description"]
        .as_str()
        .unwrap_or_else(|| command.lines().next().unwrap_or("background task"))
        .chars()
        .map(printable_character)
        .collect()
}

fn printable_character(character: char) -> char {
    if character.is_control() { ' ' } else { character }
}

fn remove_stopped_task(watches: &mut HashMap<String, Watch>, input: &Value, session: &str) {
    if let Some(id) = input["task_id"].as_str() {
        watches.remove(&format!("{session}:{id}"));
    }
}

#[derive(Default)]
struct Transcript {
    offset: u64,
    tail: String,
    ended: HashSet<String>,
}

pub(crate) fn completed(path: &str) -> HashSet<String> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<HashMap<String, Transcript>>> = std::sync::OnceLock::new();

    let Ok(mut cache) = CACHE.get_or_init(Default::default).lock() else {
        return HashSet::new();
    };

    let Ok(mut file) = std::fs::File::open(path) else {
        return HashSet::new();
    };

    let entry = cache.entry(path.into()).or_default();

    if file.metadata().is_ok_and(|meta| meta.len() < entry.offset) {
        *entry = Transcript::default();
    }

    let _ = file.seek(SeekFrom::Start(entry.offset));
    let mut bytes = Vec::new();
    if file.read_to_end(&mut bytes).is_err() {
        return entry.ended.clone();
    }

    entry.offset += bytes.len() as u64;
    entry.tail.push_str(&String::from_utf8_lossy(&bytes));

    if let Some(end) = entry.tail.rfind('\n') {
        read_completed_tasks(entry, end);

        entry.tail.drain(..=end);
    }

    entry.ended.clone()
}

fn read_completed_tasks(entry: &mut Transcript, end: usize) {
    for line in entry.tail[..=end].lines() {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };

        // the notice: queued, attached, or (delivered at once) a user message
        let text = match value["type"].as_str() {
            Some("queue-operation") => value["content"].as_str(),
            Some("attachment") => value["attachment"]["prompt"].as_str(),
            Some("user") if value["origin"]["kind"] == "task-notification" => value["message"]["content"].as_str(),
            _ => None,
        };
        let Some(text) = text.filter(|notice| notice.contains("<task-notification>")) else {
            continue;
        };

        record_completed_task(&mut entry.ended, text);
    }
}

fn record_completed_task(ended: &mut HashSet<String>, text: &str) {
    if ["completed", "failed", "killed", "cancelled", "stopped"]
        .iter()
        .any(|status| text.contains(&format!("<status>{status}</status>")))
        && let Some(id) = text
            .split_once("<task-id>")
            .and_then(|(_, rest)| rest.split_once("</task-id>"))
            .map(|(id, _)| id)
    {
        ended.insert(id.into());
    }
}

/// Watches of thread ID and its running sub-threads. None: a host was too busy to answer, live agents unknown.
pub(crate) fn load(id: &str) -> Option<Vec<Watch>> {
    let Some(thread) = crate::engine::store::load(id) else {
        return Some(Vec::new());
    };

    let mut out = watches_of(&thread, &live(&thread.id)?);

    locate(&thread, &mut out);

    for kid in &thread.kids {
        let Some(sub) = crate::engine::store::load(kid) else {
            continue;
        };

        let mut sub_watches = watches_of(&sub, &live(&sub.id)?);

        locate(&sub, &mut sub_watches);

        for watch in &mut sub_watches {
            watch.agent = format!("{} (sub)", watch.agent);
        }

        out.extend(sub_watches);
    }

    Some(out)
}

/// Gives WATCHES their files: a Claude task's output file by its id, and the file the command follows.
fn locate(thread: &crate::engine::store::Thread, watches: &mut [Watch]) {
    use super::monitor_output::{resolve, target_file, task_output, temp_roots};
    let roots = temp_roots(&thread.id);
    let dir = thread.work_dir();

    for watch in watches {
        if watch.output.is_none()
            && watch.harness == "claude"
            && let Some(session) = thread.sessions.get(&watch.session)
        {
            watch.output = task_output(&roots, session, &watch.id).map(|path| path.display().to_string());
        }

        watch.target = target_file(&watch.command).map(|path| resolve(&dir, &path));
    }
}

/// Live agents of thread ID: 0 host → empty; a host with 0 answer in time → None.
pub(crate) fn live(id: &str) -> Option<Vec<String>> {
    crate::engine::client::state_known(id).map(|state| state.live)
}

/// Watches of thread ID alone (0 sub-thread), its live agents from its host.
pub(crate) fn watches(id: &str) -> Vec<Watch> {
    let Some(thread) = crate::engine::store::load(id) else {
        return Vec::new();
    };

    let (live, _) = crate::engine::client::state(&thread.id);

    watches_of(&thread, &live)
}

/// Thread ID's host itself: 1+ watch of its LIVE agents runs (a ping of its own socket: 0 answer).
pub(crate) fn watching(id: &str, live: &[String]) -> bool {
    crate::engine::store::load(id).is_some_and(|thread| !watches_of(&thread, live).is_empty())
}

/// The Monitor calls and background commands of LIVE agents, minus the tasks their transcripts report ended.
pub(crate) fn watches_of(thread: &crate::engine::store::Thread, live: &[String]) -> Vec<Watch> {
    watches_at(thread, live, &crate::infra::config::home().join(".claude/projects"))
}

/// `watches_of`, the Claude transcripts under ROOT.
pub(crate) fn watches_at(thread: &crate::engine::store::Thread, live: &[String], root: &std::path::Path) -> Vec<Watch> {
    let rows = super::monitor_scan::rows(&thread.id, live);
    let mut watches = parse(&rows, crate::engine::now_ms());

    let transcript = |agent: &str| -> Option<String> {
        crate::infra::claude::session_file(root, thread.sessions.get(agent)?).map(|path| path.display().to_string())
    };

    let ended: HashMap<String, HashSet<String>> = watches
        .iter()
        .map(|watch| watch.session.clone())
        .collect::<HashSet<_>>()
        .into_iter()
        .filter_map(|session| Some((session.clone(), completed(&transcript(&session)?))))
        .collect();

    watches.retain(|watch| !ended.get(&watch.session).is_some_and(|ids| ids.contains(&watch.id)));

    watches
}
