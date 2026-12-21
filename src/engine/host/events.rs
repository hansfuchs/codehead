use super::{Duration, Host, INTERRUPTED, Instant, Kind, Out, json, roster, session_ended, store};

impl Host {
    pub(crate) fn harness(&mut self, agent: String, output: Out) {
        self.last = Instant::now();
        self.note_start(&agent, &output);

        match output {
            Out::Event(kind) => {
                record_harness_event(&agent, kind, self);
            }
            Out::Delta(text) => {
                self.push(&json!({"op": "delta", "agent": agent, "text": text}));
                self.live.entry(agent).or_default().push_str(&text);
            }
            // the plan's windows are the account's: 1 file for every host, under the usage key
            Out::Limits(limits) => {
                // an agent gone from the roster: Claude Code, the 1st harness to report windows
                let harness = usage_key(&agent, self).unwrap_or_else(|| "claude".into());

                crate::engine::limits::record(&harness, &limits);
            }
            Out::Mcp(harness, rows) => crate::engine::servers::record(&harness, rows),
            Out::Usage(usage) => {
                self.turn_use.insert(agent, usage);
            }
            Out::Control(id, req) => handle_control_request(&agent, id, req, self),
            Out::Exit { pid, err } => {
                handle_harness_exit(&agent, pid, &err, self);
            }
        }
    }

    /// OUTPUT of AGENT shows that a waiting message's turn runs, that it is back from its limit.
    fn note_start(&mut self, agent: &str, output: &Out) {
        let works = match output {
            Out::Event(Kind::Text { text }) => !crate::domain::chat::usage_limit(text),
            Out::Event(Kind::Tool { .. }) => true,
            _ => false,
        };

        let runs = match output {
            Out::Event(kind) => !matches!(kind, Kind::Compact { .. }),
            Out::Delta(_) | Out::Usage(_) | Out::Control(..) => true,
            Out::Limits(_) | Out::Mcp(..) | Out::Exit { .. } => false,
        };

        if runs && let Some(live) = self.sessions.get_mut(agent) {
            live.behind.started();
        }

        if works {
            self.resume_worked(agent);
        }
    }

    /// Claude Code agents: their subagent files (transcripts, nested ones, ends).
    pub(crate) fn scan_subs(&mut self) {
        self.sub_scan = Instant::now();
        let Ok(thread) = self.thread() else { return };
        let sessions: Vec<(String, String)> = thread
            .sessions
            .iter()
            .filter(|(agent, _)| roster::get(agent).is_some_and(|profile| profile.harness == "claude"))
            .map(|(agent, session)| (agent.clone(), session.clone()))
            .collect();
        let space = crate::domain::spaces::find(thread.space.as_deref()).ok().flatten();
        let root = crate::engine::accounts::claude_projects(space.as_ref());

        for (agent, kind) in self.subagents.scan(&root, &sessions) {
            self.log(Some(&agent), kind);
        }
    }

    /// Turns a crashed host left open (a `turn_start` with 0 `turn_end`): closed at start, each
    /// resumed once (`resume_cut`).
    pub(crate) fn close_open_turns(&mut self) {
        let mut open: Vec<String> = Vec::new();

        collect_open_turns(&mut open, self);

        for agent in &open {
            self.log(Some(agent), session_ended());
        }

        // an agent back from its limit gets its `continue` again (`run_resumes`)
        open.retain(|agent| !self.resume.contains_key(agent));

        for agent in &open {
            self.resume_cut(agent);
        }
    }
}

/// The usage key of AGENT (`claude`, `claude@work`, `codex`, …): its plan windows and $ sums go
/// under it. The login its session runs: the roster's can have changed since. None: 0 session,
/// the agent gone from the roster.
pub(super) fn usage_key(agent: &str, host: &Host) -> Option<String> {
    host.sessions
        .get(agent)
        .map(|live| live.login.clone())
        .filter(|login| !login.is_empty())
        .or_else(|| {
            let profile = roster::get(agent)?;
            let thread = host.thread().ok()?;
            let space = crate::domain::spaces::find(thread.space.as_deref()).ok()?;
            let account = crate::engine::accounts::login_for(&profile, space.as_ref()).ok()?;

            Some(crate::engine::accounts::key(&profile.harness, account.as_deref()))
        })
}

fn kill_unresponsive_session(killed: bool, live: &mut super::Live) {
    if killed {
        live.session.kill();
    }
}

fn handle_harness_exit(agent: &str, pid: u32, err: &str, host: &mut Host) {
    // a session the host replaced (new tool groups, new MCP servers): its reader reports the
    // end after the new session started; that end is not the new session's
    if host
        .sessions
        .get(agent)
        .is_some_and(|live| live.session.child.id() != pid)
    {
        return;
    }

    host.live.remove(agent);

    finish_failed_session(agent, err, host);

    for (master, kind) in host
        .subagents
        .exit(agent, &format!("the harness process of {agent} ended"))
    {
        host.log(Some(&master), kind);
    }

    host.asks.retain(|_, (asker, _)| *asker != agent);
}

/// How long the host loop waits for a harness that closed its stdout to end.
const EXIT_GRACE: Duration = Duration::from_millis(300);

/// How long a harness process may be gone with its stdout still open before the host ends the
/// session itself: the reader's own end comes well within it.
const ORPHAN_GRACE: Duration = Duration::from_secs(2);

impl Host {
    /// Harness processes that ended while a process they left holds their stdout (a bwrap that
    /// fails at start leaves its inner stage): the reader sees 0 end, the turn would show
    /// `working…` for good. The host ends such a session itself after `ORPHAN_GRACE`.
    pub(crate) fn reap_exited(&mut self) {
        let gone: Vec<(String, u32)> = self
            .sessions
            .iter_mut()
            .filter_map(|(agent, live)| {
                exited_for(live, ORPHAN_GRACE).then(|| (agent.clone(), live.session.child.id()))
            })
            .collect();

        for (agent, pid) in gone {
            handle_harness_exit(&agent, pid, "", self);
        }
    }
}

/// LIVE's process ended GRACE ago or longer (its 1st sighting is noted).
fn exited_for(live: &mut super::Live, grace: Duration) -> bool {
    if live.exited.is_none() && matches!(live.session.child.try_wait(), Ok(Some(_))) {
        live.exited = Some(Instant::now());
    }

    live.exited.is_some_and(|at| at.elapsed() >= grace)
}

fn finish_failed_session(agent: &str, err: &str, host: &mut Host) {
    let Some(mut live) = host.sessions.remove(agent) else {
        return;
    };

    // stdout closed or the setup failed: the process can still run. A short grace (it ends
    // at once, mostly), then kill: a wait here stops the host loop, every other agent's
    // events wait with it
    let at = Instant::now();
    let mut status = None;

    while at.elapsed() < EXIT_GRACE {
        match live.session.child.try_wait() {
            Ok(Some(exited)) => {
                status = Some(exited);
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => break,
        }
    }

    let killed = status.is_none();

    kill_unresponsive_session(killed, &mut live);

    let status = status.and_then(|exit| exit.code());

    if live.busy || killed || status.is_some_and(|code| code != 0) {
        let tail: Vec<&str> = err
            .lines()
            .rev()
            .take(6)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect();

        let message = error_message(status, &tail);

        host.log(Some(agent), Kind::Error { message });

        close_failed_turn(agent, host, &live);
    }

    // a crash mid-turn (the owner's stop removes the session first: 0 call here)
    if live.busy && !live.interrupted {
        host.after_crash(agent, live.behind.take_unstarted());
    }
}

fn error_message(status: Option<i32>, tail: &[&str]) -> String {
    if tail.is_empty() {
        format!("session ended (exit {status:?})")
    } else {
        tail.join("\n")
    }
}

fn close_failed_turn(agent: &str, host: &mut Host, live: &super::Live) {
    if live.busy {
        host.log(Some(agent), session_ended());
    }
}

/// AGENT's harness reported SESSION on MODEL: false when the log has it (stream-json repeats
/// its init line every turn), else it goes into the thread: 1 event per new session or model.
fn record_session(agent: &str, session: &str, model: &str, host: &mut Host) -> bool {
    let known = host
        .thread()
        .is_ok_and(|thread| thread.sessions.get(agent).map(String::as_str) == Some(session));
    let switched = host
        .models
        .insert(agent.to_string(), model.to_string())
        .is_some_and(|old| old != model);
    if known && !switched {
        return false;
    }

    let (agent_name, session_id) = (agent.to_string(), session.to_string());

    let _ = store::update(&host.id, move |thread| {
        thread.fork.retain(|forked| *forked != agent_name);
        thread.sessions.insert(agent_name, session_id);
    });

    true
}

fn record_harness_event(agent: &String, mut kind: Kind, host: &mut Host) {
    let mut pending_resume: Option<String> = None;

    if host.ends_compaction(agent, &mut kind) {
        return;
    }

    if matches!(kind, Kind::Text { .. } | Kind::Tool { .. } | Kind::TurnEnd { .. }) {
        host.live.remove(agent);
    }

    // an interrupted turn: Claude Code ends it with `error_during_execution`
    if let Kind::TurnEnd { error, .. } = &mut kind
        && let Some(live) = host.sessions.get_mut(agent)
        && std::mem::take(&mut live.interrupted)
        && error.is_some()
    {
        *error = Some(INTERRUPTED.into());
    }

    match &kind {
        Kind::Session { session, model } if !record_session(agent, session, model, host) => return,
        Kind::Text { .. } | Kind::Thought { .. } | Kind::Tool { .. } => {
            // an edit in another repo / worktree: that checkout joins the thread
            if let Kind::Tool { name, input, .. } = &kind
                && let Ok(thread) = host.thread()
            {
                crate::engine::checkouts::note(&thread, name, input);
                note_repeat(agent, name, input, host);
            }

            // a queued message runs as its own turn: it starts with output
            if let Some(live) = host.sessions.get_mut(agent)
                && !live.busy
            {
                live.busy = true;
                host.log(Some(agent), Kind::TurnStart);
            }
        }
        Kind::TurnEnd { cost, error, .. } => {
            record_turn_end(agent, host, &mut pending_resume, *cost, error.as_deref());
        }
        _ => {}
    }

    // a task tool call starts a subagent, its result ends it
    let subs = host.subagents.event(agent, &kind);

    let boundary = matches!(kind, Kind::ToolResult { .. } | Kind::TurnEnd { .. });

    let (ended, blocked) = match &kind {
        Kind::TurnEnd { error, .. } => (Some(error.clone()), None),
        Kind::ToolResult { ok: false, output, .. } => (None, crate::engine::sandbox::blocked_path(output)),
        _ => (None, None),
    };

    host.log(Some(agent), kind);
    sandbox_hint(agent, blocked, host);

    if boundary {
        host.sequence_boundary(agent);
    }

    for (master, event) in subs {
        host.log(Some(&master), event);
    }

    if let Some(error) = ended {
        check_after_turn(host);
        host.resumed_turn_ended(agent, error.as_deref());
    }

    // a usage limit ended the turn: the resume goes in the log after the turn end
    if let Some(limit_error) = pending_resume {
        host.schedule_resume(agent, &limit_error);
    }
}

/// Calls of 1 tool with the same input in a row from which the owner hears of it: an agent in
/// a loop burns its context on 1 call.
const REPEATS: u32 = 4;

/// AGENT called tool NAME with INPUT: the same call `REPEATS` times in a row → 1 line for the
/// owner (a message steers the agent out).
fn note_repeat(agent: &str, name: &str, input: &serde_json::Value, host: &mut Host) {
    let call = format!("{name} {input}");

    let count = match host.repeats.get(agent) {
        Some((last, count)) if *last == call => count + 1,
        _ => 1,
    };

    host.repeats.insert(agent.to_string(), (call, count));

    if count == REPEATS {
        host.log(
            Some(agent),
            Kind::Error {
                message: format!(
                    "{agent} made the same {name} call {REPEATS} times in a row: stuck? a message steers it"
                ),
            },
        );
    }
}

/// A tool call the sandbox refused (PATH): the owner hears it once per path, with where to
/// grant it. The agent sees its own error and may try another way.
fn sandbox_hint(agent: &str, path: Option<String>, host: &mut Host) {
    // 0 sandbox: a refusal is the file system's own
    if crate::infra::config::sandbox().tier == "off" {
        return;
    }

    let Some(path) = path.filter(|path| host.blocked.insert(path.clone())) else {
        return;
    };

    host.log(
        Some(agent),
        Kind::Error {
            message: format!("the sandbox blocked {path} · the thread's access: quick menu, w"),
        },
    );
}

fn record_turn_end(agent: &str, host: &mut Host, pending_resume: &mut Option<String>, cost: f64, error: Option<&str>) {
    host.turn_use.remove(agent);

    if let Some(live) = host.sessions.get_mut(agent) {
        live.busy = false;
    }

    // a sub-thread: its turns count towards its end; an error fails it
    host.kid.turns += 1;

    let limit = error.filter(|message| crate::domain::chat::usage_limit(message));

    // a limit is a wait, not the end: the sub-thread goes on after it
    if error.is_some() && limit.is_none() {
        host.kid.failed = error.map(String::from);
    }

    *pending_resume = limit.map(String::from);

    // the harness's $: the base of the $ per % of its plan windows
    if let Some(harness) = usage_key(agent, host) {
        crate::engine::limits::add_cost(&harness, cost);
    }

    // a turn ends: its open asks are moot (the view drops them too)
    host.asks.retain(|_, (asker, _)| asker.as_str() != agent);

    // its edits go in the log of edits (the next note of every other agent)
    if let Ok(thread) = host.thread() {
        let idle = !host.sessions.values().any(|live| live.busy);

        let steps = host.take_steps(agent);

        crate::engine::edits::turn_end(&host.id, &thread.work_dir(), agent, idle, steps);
    }
}

/// After the turn end is in the log: the checks' row lands under its band.
fn check_after_turn(host: &Host) {
    let Ok(thread) = host.thread() else {
        return;
    };

    let idle = !host.sessions.values().any(|live| live.busy);

    // codehead runs the checks itself: the agent's word counts for 0
    crate::engine::checks::after_turn(&host.id, &thread.work_dir());

    // benches: only once every agent stopped (never while an agent builds)
    crate::engine::bench::after_turn(&host.id, &thread.work_dir(), idle);
}

fn handle_control_request(agent: &str, id: String, req: serde_json::Value, host: &mut Host) {
    if req["subtype"] == "hook_callback" {
        host.edit_hook(agent, id, &req);
        return;
    }

    let files = crate::engine::checkouts::edited(req["tool_name"].as_str().unwrap_or_default(), &req["input"]);
    let edits = !files.is_empty() && req["tool_name"] != "Bash";

    // a harness with hooks claimed them already
    if edits && host.sessions.get(agent).is_some_and(|live| !live.session.hooks()) {
        host.claim(agent, id, files, super::edit_claims::Waits::Permission(req));
        return;
    }

    decide(agent, id, req, host);
}

/// Request ID of AGENT: the host's own yes, else an ask for the owner.
pub(super) fn decide(agent: &str, id: String, req: serde_json::Value, host: &mut Host) {
    // ACP agents: the mode decides what runs without the owner, auto-allowed MCP
    // servers run always
    if let Some(live) = host.sessions.get_mut(agent)
        && live.session.host_allows()
        && let Some(profile) = roster::get(agent)
        && let tool = req["tool_name"].as_str().unwrap_or_default()
        && (crate::engine::guard::auto_allow(
            &profile.mode,
            tool,
            req["input"]["_kind"].as_str().unwrap_or_default(),
            &req["input"],
        ) || crate::engine::servers::acp_auto_allowed(tool, &crate::engine::servers::for_agent(&profile)))
    {
        if let Err(error) = live.session.allow(&id, &json!({})) {
            host.log(
                Some(agent),
                Kind::Error {
                    message: format!("auto-allow: {error}"),
                },
            );
        }

        return;
    }

    if req["subtype"] == "can_use_tool" {
        // an ask of a subagent: its name and master go with it
        let mut input = req["input"].clone();

        if let Some((_, subagent)) = req["agent_id"].as_str().and_then(|task| host.subagents.by_task(task))
            && input.is_object()
        {
            input["_subagent"] = json!(subagent.description);
        }

        host.log(
            Some(agent),
            Kind::Ask {
                id: id.clone(),
                tool: req["tool_name"].as_str().unwrap_or_default().into(),
                input,
            },
        );
        host.asks.insert(id, (agent.to_string(), req));
    }
}

impl Host {
    /// GATE as an ask in the thread view: a command ask with its why; the owner's answer goes
    /// to the waiting call (`command_answer`).
    pub(crate) fn open_gate(&mut self, gate: super::Gate) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let count = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let id = format!("gate-{}-{count}", crate::engine::now_ms());
        let input = json!({"command": gate.command, "description": gate.why});

        self.log(
            Some(&gate.agent),
            Kind::Ask {
                id: id.clone(),
                tool: "Bash".into(),
                input: input.clone(),
            },
        );
        self.asks
            .insert(id.clone(), (gate.agent, json!({"gate": true, "input": input})));
        self.gates.insert(id, gate.answer);
    }
}

fn collect_open_turns(open: &mut Vec<String>, host: &Host) {
    for event in store::events(&host.id) {
        let Some(agent) = event.agent else { continue };

        match event.kind {
            Kind::TurnStart if !open.contains(&agent) => open.push(agent),
            Kind::TurnEnd { .. } | Kind::Leave => open.retain(|other| *other != agent),
            _ => {}
        }
    }
}
