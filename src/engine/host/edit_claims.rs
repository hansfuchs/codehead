//! Before an agent changes a file, every codehead window says whether the owner has it
//! (`editor_link`); a file of the owner's makes the agent wait, then do the rest first. The
//! windows hear what each agent does: they time the locks.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::{Host, Input, Kind, Value, json};
use crate::engine::editor_link::{self, Answer, Message, News};
use crate::engine::edits::Steps;

/// The 1st wait for a file of the owner's: after it the agent does the rest of its task.
const FIRST_WAIT: Duration = Duration::from_secs(30);
/// The wait once the agent comes back for it (Claude Code ends a hook after 1 h).
const LAST_WAIT: Duration = Duration::from_mins(50);
const EVERY: Duration = Duration::from_millis(500);

/// What waits for a claim's end in the agent's session.
pub(super) enum Waits {
    /// Claude Code's hook before an edit.
    Hook,
    /// The permission request of an edit: it goes on the usual way.
    Permission(Value),
}

/// The end of AGENT's claim on FILES, for its request ID.
pub(crate) struct Claimed {
    agent: String,
    id: String,
    files: Vec<PathBuf>,
    waits: Waits,
    /// The files are locked for it; Err: why they stay the owner's.
    outcome: Result<bool, String>,
    last: bool,
}

#[derive(Default)]
pub(super) struct EditClaims {
    /// Per agent: the files a window locked for it.
    held: HashMap<String, Vec<PathBuf>>,
    /// Files an agent waited for in vain in this turn.
    refused: HashSet<(String, PathBuf)>,
    /// Per agent: its claims live as long as this.
    waiting: HashMap<String, Arc<()>>,
    /// Running tool calls: whose, the files they edit (empty: 0 edit).
    calls: HashMap<String, (String, Vec<PathBuf>)>,
    /// Per agent: its edits in this turn, for `> undo`.
    steps: HashMap<String, Steps>,
}

impl EditClaims {
    fn forget(&mut self, agent: &str) {
        self.held.remove(agent);
        self.waiting.remove(agent);
        self.refused.retain(|(name, _)| name != agent);
        self.calls.retain(|_, (name, _)| name != agent);
    }

    /// What the windows hear of KIND of AGENT; None: nothing.
    fn news(&mut self, agent: &str, kind: &Kind) -> Vec<News> {
        match kind {
            Kind::Ask { .. } => vec![News::Asks],
            Kind::TurnEnd { .. } | Kind::Leave => {
                self.forget(agent);
                vec![News::Ended]
            }
            Kind::Tool { id, name, input } => {
                let files = edits(name, input);
                let runs = files.is_empty() && self.held.contains_key(agent);

                self.calls.insert(id.clone(), (agent.to_string(), files));

                let what = input["command"].as_str().unwrap_or(name).to_string();

                runs.then_some(News::Running { what }).into_iter().collect()
            }
            Kind::ToolResult { id, ok, .. } => self.ended(agent, id, *ok),
            _ => Vec::new(),
        }
    }

    fn ended(&mut self, agent: &str, id: &str, good: bool) -> Vec<News> {
        let Some((_, files)) = self.calls.remove(id) else {
            return Vec::new();
        };
        if good && !files.is_empty() {
            return files.into_iter().map(|file| News::Edited { file }).collect();
        }

        let runs = self
            .calls
            .values()
            .any(|(name, files)| name == agent && files.is_empty());

        if runs { Vec::new() } else { vec![News::Ran] }
    }

    /// What AGENT reads after it edited FILES: the other files it keeps from the owner.
    fn reminder(&self, agent: &str, files: &[PathBuf]) -> Option<String> {
        let others: Vec<String> = self
            .held
            .get(agent)?
            .iter()
            .filter(|file| !files.contains(file))
            .map(|file| file.display().to_string())
            .collect();

        (!others.is_empty()).then(|| {
            format!(
                "The owner can't type in {} until you are done with it: codehead's `file_done`, once you will not change it again before your answer.",
                others.join(", ")
            )
        })
    }
}

/// The files tool NAME with INPUT changes.
fn edits(name: &str, input: &Value) -> Vec<PathBuf> {
    if name == "Bash" {
        return Vec::new();
    }

    crate::engine::checkouts::edited(name, input)
}

impl Host {
    /// The windows hear of KIND of AGENT (each event of the log comes by here).
    pub(super) fn tell_windows(&self, agent: Option<&str>, kind: &Kind) {
        let Some(agent) = agent else { return };
        let mut news = self.claims.borrow_mut().news(agent, kind);

        self.note_steps(agent, kind, &news);

        if !editor_link::any_window() {
            return;
        }

        if matches!(kind, Kind::TurnStart)
            && let Ok(thread) = self.thread()
        {
            news.push(News::Started { dir: thread.work_dir() });
        }

        for news in news {
            editor_link::tell(self.message(agent, news));
        }
    }

    /// `> undo` takes each edit back on its own: what NEWS of KIND says AGENT edited.
    fn note_steps(&self, agent: &str, kind: &Kind, news: &[News]) {
        let mut claims = self.claims.borrow_mut();

        if matches!(kind, Kind::TurnStart) {
            claims.steps.remove(agent);
        }

        let Some(steps) = claims.steps.get_mut(agent) else {
            return;
        };

        let edited = news.iter().filter_map(|news| match news {
            News::Edited { file } => Some(file),
            _ => None,
        });

        for file in edited {
            steps.ended(file);
        }
    }

    /// AGENT's edits in the turn that ends.
    pub(super) fn take_steps(&self, agent: &str) -> Steps {
        self.claims.borrow_mut().steps.remove(agent).unwrap_or_default()
    }

    fn message(&self, agent: &str, news: News) -> Message {
        Message {
            thread: self.id.clone(),
            agent: agent.to_string(),
            news,
        }
    }

    /// Request ID of AGENT, a hook of Claude Code around an edit.
    pub(super) fn edit_hook(&mut self, agent: &str, id: String, request: &Value) {
        let input = &request["input"];
        let files = edits(input["tool_name"].as_str().unwrap_or_default(), &input["tool_input"]);

        if request["callback_id"] == "pre" {
            self.claim(agent, id, files, Waits::Hook);
            return;
        }

        let output = self.claims.borrow().reminder(agent, &files).map_or_else(
            || json!({}),
            |text| json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": text}}),
        );

        self.answer_hook(agent, &id, &output);
    }

    fn answer_hook(&mut self, agent: &str, id: &str, output: &Value) {
        let Some(live) = self.sessions.get_mut(agent) else {
            return;
        };

        if let Err(error) = live.session.answer_hook(id, output) {
            self.log(
                Some(agent),
                Kind::Error {
                    message: format!("hook: {error}"),
                },
            );
        }
    }

    /// AGENT's request ID goes on once FILES are its to change.
    pub(super) fn claim(&mut self, agent: &str, id: String, files: Vec<PathBuf>, waits: Waits) {
        let mut claims = self.claims.borrow_mut();
        let again = |file: &PathBuf| claims.refused.contains(&(agent.to_string(), file.clone()));
        let last = files.iter().any(again);
        let alive = Arc::downgrade(claims.waiting.entry(agent.to_string()).or_default());

        drop(claims);

        let mut claimed = Claimed {
            agent: agent.to_string(),
            id,
            files,
            waits,
            outcome: Ok(false),
            last,
        };

        let Some(sender) = self
            .inputs
            .clone()
            .filter(|_| !claimed.files.is_empty() && editor_link::any_window())
        else {
            self.claim_done(claimed);
            return;
        };

        let asked: Vec<Message> = claimed
            .files
            .iter()
            .map(|file| self.message(agent, News::Claim { file: file.clone() }))
            .collect();

        std::thread::spawn(move || {
            claimed.outcome = wait(&asked, last, &alive)?;
            sender.send(Input::Claimed(claimed)).ok()
        });
    }

    pub(super) fn claim_done(&mut self, claimed: Claimed) {
        let Claimed {
            agent,
            id,
            files,
            waits,
            outcome,
            last,
        } = claimed;

        let locked = match outcome {
            Ok(locked) => locked,
            Err(why) => {
                self.refuse(&agent, &id, &files, &waits, &why, last);
                return;
            }
        };

        let dir = self.thread().map(|thread| thread.work_dir());
        let mut claims = self.claims.borrow_mut();

        if let Ok(dir) = &dir {
            claims.steps.entry(agent.clone()).or_default().begin(dir, &files);
        }

        if locked {
            let held = claims.held.entry(agent.clone()).or_default();

            held.retain(|file| !files.contains(file));
            held.extend(files);
        }

        drop(claims);

        match waits {
            Waits::Hook => self.answer_hook(&agent, &id, &json!({})),
            Waits::Permission(request) => super::events::decide(&agent, id, request, self),
        }
    }

    /// FILES stay the owner's: request ID of AGENT gets a no with what to do next.
    fn refuse(&mut self, agent: &str, id: &str, files: &[PathBuf], waits: &Waits, why: &str, last: bool) {
        let names: Vec<String> = files
            .iter()
            .filter_map(|file| file.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .collect();
        let names = names.join(", ");

        let next = if last {
            "Leave it. Say in your answer which change to it is missing."
        } else {
            "Do the rest of your task first, then make this edit again: codehead waits for the owner then. Never write the file another way."
        };

        let text = format!("The owner works in {names} ({why}). {next}");

        self.claims
            .borrow_mut()
            .refused
            .extend(files.iter().map(|file| (agent.to_string(), file.clone())));

        if last {
            let note = format!("it needed {names}");

            self.log(
                Some(agent),
                Kind::Status {
                    state: "blocked".into(),
                    note,
                },
            );
        }

        match waits {
            Waits::Hook => self.answer_hook(
                agent,
                id,
                &json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": text}}),
            ),
            Waits::Permission(_) => {
                let live = self.sessions.get_mut(agent);
                let _ = live.map(|live| live.session.deny(id, &text));
            }
        }
    }

    /// The `file_done` tool: AGENT changes FILE no more in this turn.
    pub(super) fn file_done(&self, request: &Value) -> Result<Value, String> {
        let agent = request["agent"].as_str().unwrap_or_default();
        let file = self
            .thread()?
            .work_dir()
            .join(request["file"].as_str().ok_or("file: the path")?);

        if let Some(held) = self.claims.borrow_mut().held.get_mut(agent) {
            held.retain(|other| *other != file);
        }

        editor_link::tell(self.message(agent, News::Done { file }));
        Ok(json!({}))
    }
}

/// Every file of ASKED is the agent's (true: locked for it) in time, at the LAST try longer; Err: why not. None:
/// its turn ended meanwhile.
fn wait(asked: &[Message], last: bool, alive: &Weak<()>) -> Option<Result<bool, String>> {
    let limit = if last { LAST_WAIT } else { FIRST_WAIT };
    let started = Instant::now();

    loop {
        alive.upgrade()?;
        let answers: Vec<Answer> = asked.iter().flat_map(editor_link::ask).collect();

        let why = answers.iter().find_map(|answer| match answer {
            Answer::Wait { why } => Some(why.clone()),
            _ => None,
        });
        let Some(why) = why else {
            return Some(Ok(answers.contains(&Answer::Locked)));
        };

        if started.elapsed() >= limit {
            return Some(Err(why));
        }

        std::thread::sleep(EVERY);
    }
}

#[cfg(test)]
#[path = "host_claim_tests.rs"]
mod tests;
