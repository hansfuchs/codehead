use super::{Event, Host, Kind, Live, PathBuf, Sender, Value, harness, json, roster, session_ended, socket, store};

impl Host {
    pub(crate) fn log(&self, agent: Option<&str>, kind: Kind) {
        let turn_end = matches!(kind, Kind::TurnEnd { .. });

        if matches!(kind, Kind::TurnStart) {
            self.note_watch();
        }

        self.tell_windows(agent, &kind);

        for effect in agent.map_or_default(|agent| self.effect_of(agent, &kind)) {
            self.append(agent, Kind::Effect(effect));
        }

        self.append(agent, self.kept(kind));

        self.push(&json!({"op": "wake"}));

        if turn_end {
            self.guard_watch(agent);
        }
    }

    fn append(&self, agent: Option<&str>, kind: Kind) {
        if let Err(error) = store::append(&self.id, &Event::new(agent, kind)) {
            eprintln!("log: {error}");
        }
    }

    /// KIND as the log gets it: a long output whole on the disk, its ends in the log.
    fn kept(&self, kind: Kind) -> Kind {
        match kind {
            Kind::ToolResult { id, ok, output } => {
                let output = store::outputs::keep(&self.id, &id, &output);

                Kind::ToolResult { id, ok, output }
            }
            _ => kind,
        }
    }

    /// What codehead itself saw of KIND of AGENT (`engine::effects`).
    fn effect_of(&self, agent: &str, kind: &Kind) -> Vec<store::effect::Effect> {
        if !crate::engine::effects::counts(kind) {
            return Vec::new();
        }

        let Ok(thread) = self.thread() else {
            return Vec::new();
        };

        let dirs: Vec<PathBuf> = thread
            .all_checkouts()
            .iter()
            .map(|checkout| PathBuf::from(&checkout.dir))
            .collect();
        let busy: Vec<String> = self
            .sessions
            .iter()
            .filter(|(_, session)| session.busy)
            .map(|(name, _)| name.clone())
            .collect();
        let site = crate::engine::effects::Site {
            id: &self.id,
            dirs: &dirs,
            busy: &busy,
        };

        self.effects.borrow_mut().event(&site, agent, kind)
    }

    /// Notes the repo's refs and what runs later, unless another agent's turn noted them already.
    fn note_watch(&self) {
        let mut watch = self.watch.borrow_mut();

        // `refs` stays None outside a repo: `later` marks a noted turn
        if watch.later.is_some() {
            return;
        }

        let Ok(thread) = self.thread() else { return };

        watch.refs = crate::engine::ref_guard::snapshot(&thread.work_dir());
        watch.own = crate::engine::ref_guard::own_branches(&thread.all_checkouts());
        watch.later = Some(crate::engine::later_guard::snapshot(&watched_dirs(&thread)));
    }

    /// Once 0 other agent is at work: moved refs of other work and changes in what runs later, as 1 guard event.
    fn guard_watch(&self, agent: Option<&str>) {
        if self.sessions.values().any(|session| session.busy) {
            return;
        }

        let Ok(thread) = self.thread() else { return };
        let (refs, later) = self.watch_notes(&thread);

        self.watch.replace(super::Watch::default());

        if !refs.is_empty() || !later.is_empty() {
            self.log(agent, Kind::Guard { refs, later });
        }
    }

    fn watch_notes(&self, thread: &store::Thread) -> (Vec<store::MovedRef>, Vec<String>) {
        let watch = self.watch.borrow();

        // the thread's checkouts now: a checkout the turn added makes its branch the thread's own
        let mine = crate::engine::ref_guard::Mine {
            dirs: thread
                .all_checkouts()
                .iter()
                .map(|checkout| PathBuf::from(&checkout.dir))
                .collect(),
            threads: &store::records,
        };

        let moved = watch.refs.as_ref().map_or_else(Vec::new, |before| {
            crate::engine::ref_guard::report(&thread.work_dir(), before, &watch.own, &mine)
        });

        let changed = watch.later.as_ref().map_or_else(Vec::new, |before| {
            crate::engine::later_guard::changed(before, &crate::engine::later_guard::snapshot(&watched_dirs(thread)))
        });

        (moved, changed)
    }

    /// A view subscribed: the live text so far first, then each push.
    pub(crate) fn subscribe(&self, subscriber: Sender<String>) {
        for (agent, text) in &self.live {
            let _ = subscriber.send(json!({"op": "live", "agent": agent, "text": text}).to_string());
        }

        self.subs.borrow_mut().push(subscriber);
    }
    /// Send VALUE as 1 line to each subscribed view; closed views go.
    pub(crate) fn push(&self, value: &Value) {
        let line = value.to_string();

        self.subs
            .borrow_mut()
            .retain(|subscriber| subscriber.send(line.clone()).is_ok());
    }
    pub(crate) fn thread(&self) -> Result<store::Thread, String> {
        store::load(&self.id).ok_or_else(|| format!("thread {} gone", self.id))
    }
    /// The thread with AGENT on it: an active agent not on it yet joins.
    fn join(&mut self, agent: &str) -> Result<store::Thread, String> {
        let thread = self.thread()?;
        if thread.agents.iter().any(|member| member == agent) {
            return Ok(thread);
        }

        // join, ⇄ replace, a sequence step, `send`: each comes here before its 1st turn
        may_join(agent, &thread)?;
        let thread = store::update(&self.id, |stored| stored.agents.push(agent.to_string()))?;

        self.log(Some(agent), Kind::Join);

        Ok(thread)
    }

    /// AGENT on the thread (joins it first), with a running session.
    pub(crate) fn ensure(&mut self, agent: &str) -> Result<(), String> {
        let mut thread = self.join(agent)?;

        if self.carrying.contains_key(agent) {
            return Ok(());
        }

        let (profile, space) = profile_in_space(agent, &thread)?;
        let mcp = crate::engine::servers::stamp(&profile);
        let access = access_stamp(&thread);
        let login = profile.login();
        let signed = crate::engine::accounts::stamp(&profile.harness, profile.account.as_deref());

        // the MCP servers, sandbox access, login or token changed: an idle session restarts and resumes
        let ready = self.sessions.get(agent).is_some_and(|live| {
            live.busy || (live.mcp == mcp && live.access == access && live.login == login && live.signed == signed)
        });
        if ready {
            return Ok(());
        }

        remove_idle_session(agent, self);

        let system = harness::system_prompt(&profile, &thread);
        let dir = thread.work_dir();

        if let Some(settled) = crate::engine::checkouts::settle(&thread) {
            thread = settled;
        }

        scan_home_first(agent, self);

        let extra: Vec<PathBuf> = thread
            .all_checkouts()
            .into_iter()
            .skip(1)
            .map(|checkout| PathBuf::from(checkout.dir))
            .filter(|path| path.is_dir())
            .collect();
        let spec = harness::Spec {
            agent: &profile,
            thread: &self.id,
            dir: &dir,
            resume: thread.sessions.get(agent).map(String::as_str),
            fork: thread.fork.iter().any(|forked| forked == agent),
            system: &system,
            exe: &self.exe,
            extra: &extra,
            space: space.as_ref(),
        };
        let session = harness::spawn(&spec, self.harness_tx.clone())?;

        log_prefix(agent, &system, self);

        self.sessions.insert(
            agent.to_string(),
            Live {
                session,
                busy: false,
                interrupted: false,
                mcp,
                access,
                login,
                signed,
                exited: None,
                behind: super::compact::Behind::default(),
            },
        );

        Ok(())
    }

    pub(crate) fn deliver(&mut self, agent: &str, text: &str) -> Result<(), String> {
        // the worktree setup runs: the message waits for its end
        if self.setup_running {
            self.queue.push((agent.to_string(), text.to_string()));

            // its session boots meanwhile (a harness takes seconds): only the message waits
            self.boot_queued();
            self.save_waiting();
            return Ok(());
        }

        // a sub-thread works in the same checkout: the message waits for its end (`sub_done`)
        if let Some(held) = hold_for_sub_thread(agent, text, self) {
            return held;
        }

        self.ensure(agent)?;

        // the summary of its last session is on its way: the message goes with it
        if let Some(texts) = self.carrying.get_mut(agent) {
            texts.push(text.to_string());
            self.save_waiting();
            return Ok(());
        }

        self.compact_if_cold(agent);
        let mut text = self.take_carry(agent, text);

        append_map(agent, &mut text, self);

        // edits since the agent's last turn (not its own) and new thread facts go last: the message's own text first
        append_edits(agent, &mut text, self)?;
        append_facts(agent, &mut text, self);
        append_checks(agent, &mut text, self);

        let live = self.sessions.get_mut(agent).ok_or("0 session")?;

        live.session.prompt(&text)?;
        live.behind.sent(&text);

        if !live.busy {
            live.busy = true;
            self.log(Some(agent), Kind::TurnStart);
        }

        Ok(())
    }

    /// The waiting messages go out, each with NOTE on top.
    pub(crate) fn release_queue(&mut self, note: Option<&str>) {
        let queue = std::mem::take(&mut self.queue);

        self.save_waiting();

        for (agent, text) in queue {
            let text = match note {
                Some(note) => format!("{note}\n\n{text}"),
                None => text,
            };

            deliver_or_fail(&agent, &text, self);
        }
    }

    /// The messages of the last command go out (its reply went first).
    pub(crate) fn deliver_later(&mut self) {
        for (agent, text) in std::mem::take(&mut self.later) {
            deliver_or_fail(&agent, &text, self);
        }
    }
    pub(crate) fn stop(&mut self) {
        let sessions: Vec<(String, Live)> = self.sessions.drain().collect();

        for (agent, live) in sessions {
            stop_session(&agent, live, self);
        }

        let _ = std::fs::remove_file(socket(&self.id));
        let _ = std::fs::remove_file(crate::engine::build::marker(&self.id));
    }
}

/// The sandbox access of THREAD as it applies now (its own + the settings' defaults).
pub(super) fn access_stamp(thread: &store::Thread) -> String {
    serde_json::to_string(&crate::domain::sandbox_access::of_record(thread)).unwrap_or_default()
}

/// The error goes in the log; a sub-thread fails with it, as 0 turn ever will end.
fn undelivered(agent: &str, error: String, host: &mut Host) {
    host.kid.failed.insert(agent.to_string(), error.clone());
    host.kid.turns += 1;
    host.log(Some(agent), Kind::Error { message: error });
}

/// The 1st scan of $HOME takes seconds in which AGENT looked idle: the card shows `scanning…`. Saved scan: 0 event.
fn scan_home_first(agent: &str, host: &mut Host) {
    let home = crate::infra::config::home();
    if crate::engine::sandbox::scanned(&home) {
        return;
    }

    host.log(Some(agent), Kind::Scan { done: false });
    crate::engine::sandbox::scan_now(&home);
    host.log(Some(agent), Kind::Scan { done: true });
}

fn log_prefix(agent: &str, system: &str, host: &Host) {
    host.log(
        Some(agent),
        Kind::Prefix {
            system: system.len() as u64,
            tools: crate::engine::mcp::schema_bytes() as u64,
        },
    );
}

/// Only when they changed since AGENT got them last: they stay out of the system prompt (its cache).
fn append_facts(agent: &str, text: &mut String, host: &mut Host) {
    let Ok(thread) = host.thread() else { return };
    let facts = harness::thread_facts(agent, &thread, &roster::active());
    if host.told.get(agent) == Some(&facts) {
        return;
    }

    text.push_str("\n\n");
    text.push_str(&facts);
    host.told.insert(agent.to_string(), facts);
}

/// Only with the first message of a new conversation: the agent knows the layout before it writes new code.
fn append_map(agent: &str, text: &mut String, host: &Host) {
    let Ok(thread) = host.thread() else { return };
    if host.told.contains_key(agent) || thread.sessions.contains_key(agent) {
        return;
    }

    let harness = roster::get(agent).map_or_else(String::new, |profile| profile.harness);
    if harness::level_for(&harness) == harness::LeanCode::Off {
        return;
    }

    if let Some(map) = harness::first_map(&thread.work_dir()) {
        text.push_str(&map);
    }
}

/// Red checks (every agent), the density note, the 1 ask to confirm the checks, the bench notes (the lead).
fn append_checks(agent: &str, text: &mut String, host: &mut Host) {
    let Ok(thread) = host.thread() else { return };
    let lead = thread.agents.first().is_some_and(|first| first == agent);
    let nudge = lead
        .then(|| crate::engine::checks::nudge(&host.id, &thread.work_dir()))
        .flatten();
    let bench = lead
        .then(|| crate::engine::bench::nudge(&host.id, &thread.work_dir()))
        .flatten();

    let density = crate::engine::edits::take_density(&host.id, agent);
    let comments = crate::engine::edits::take_comments(&host.id, agent);

    for note in [
        crate::engine::checks::red_note(&host.id),
        density,
        comments,
        nudge,
        bench,
    ]
    .into_iter()
    .flatten()
    {
        text.push_str("\n\n");
        text.push_str(&note);
    }
}

fn remove_idle_session(agent: &str, host: &mut Host) {
    if let Some(mut live) = host.sessions.remove(agent) {
        live.session.kill();
    }
}

fn append_edits(agent: &str, text: &mut String, host: &mut Host) -> Result<(), String> {
    if host.sessions.get(agent).is_some_and(|live| !live.busy) {
        let others = host.sessions.iter().any(|(name, live)| name != agent && live.busy);
        let dir = host.thread()?.work_dir();

        if let Some(edits) = crate::engine::edits::turn_start(&host.id, &dir, agent, others) {
            host.log(
                Some(agent),
                Kind::Edits {
                    summary: edits.summary,
                    size: edits.text.len() as u64,
                },
            );
            *text = format!("{text}\n\n{}", edits.text);
        }
    }

    Ok(())
}

fn hold_for_sub_thread(agent: &str, text: &str, host: &mut Host) -> Option<Result<(), String>> {
    if host.thread().is_ok_and(|thread| !thread.kids.is_empty()) {
        if host.held.is_empty() {
            host.log(
                None,
                Kind::SubThread {
                    id: String::new(),
                    title: String::new(),
                    state: "held".into(),
                    text: "messages wait until the sub-thread ends (same checkout)".into(),
                },
            );
        }

        host.held.push((agent.to_string(), text.to_string()));
        host.save_waiting();
        return Some(Ok(()));
    }

    None
}

pub(super) fn deliver_or_fail(agent: &str, text: &str, host: &mut Host) {
    if let Err(error) = host.deliver(agent, text) {
        undelivered(agent, error, host);
    }
}

fn stop_session(agent: &str, mut live: Live, host: &mut Host) {
    live.session.kill();

    // a turn the stop cut: closed in the log (else the view shows it at work forever)
    if live.busy {
        host.log(Some(agent), session_ended());
    }
}

/// The dirs where what runs later is watched: THREAD's checkouts and the main checkouts of their repos.
fn watched_dirs(thread: &store::Thread) -> Vec<PathBuf> {
    let mut dirs = checkout_dirs(thread);
    let roots: Vec<PathBuf> = dirs
        .iter()
        .filter_map(|dir| crate::domain::threads::repo_root(dir))
        .collect();

    for root in roots {
        if !dirs.contains(&root) {
            dirs.push(root);
        }
    }

    dirs
}

/// The dirs of THREAD's checkouts.
fn checkout_dirs(thread: &store::Thread) -> Vec<PathBuf> {
    thread
        .all_checkouts()
        .into_iter()
        .map(|checkout| PathBuf::from(checkout.dir))
        .collect()
}

/// AGENT's profile with its login in the thread's space: a space never borrows a login of another.
fn profile_in_space(
    agent: &str,
    thread: &store::Thread,
) -> Result<(roster::Agent, Option<crate::domain::spaces::Space>), String> {
    let mut profile = roster::get(agent).ok_or_else(|| format!("no agent {agent}"))?;
    let space = crate::domain::spaces::find(thread.space.as_deref())?;

    if space.is_some() {
        let spaces = crate::domain::spaces::load(&crate::domain::spaces::dir())?.len();
        let off = crate::engine::remote::tier_of(Some(thread)) == crate::infra::sandbox::Tier::Off;

        crate::engine::sandbox::refusal(&profile, thread, off, spaces)?;
    }

    profile.account = crate::engine::accounts::login_for(&profile, space.as_ref())?;

    if space.is_some() {
        let spaces = crate::domain::spaces::all();

        profile.mcp = crate::engine::servers::in_space(&profile.mcp, &spaces, thread.space.as_deref());
    }

    Ok((profile, space))
}

/// AGENT exists and THREAD's space lets it in.
pub(super) fn may_join(agent: &str, thread: &store::Thread) -> Result<(), String> {
    let profile = roster::get(agent)
        .filter(|profile| !profile.archived)
        .ok_or_else(|| format!("no agent {agent}"))?;

    if thread.space.is_some() {
        crate::engine::accounts::reach(&profile, thread.space.as_deref(), &crate::domain::spaces::all())?;
    }

    Ok(())
}
