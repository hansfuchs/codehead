use super::{
    Duration, HashMap, Host, IDLE, Input, Instant, Kid, Out, Path, SIGNALED, Sender, Value, bind, catch_signals, json,
    mpsc, pin_branch, serve, store,
};

/// Run the host of thread ID until idle or `stop`.
pub(crate) fn run(id: &str) -> ! {
    let Some(thread) = store::load(id) else {
        eprintln!("codehead host: no thread {id}");
        std::process::exit(2)
    };

    let (listener, lock) = match bind(&thread.id) {
        Ok(bound) => bound,
        Err(error) => {
            eprintln!("codehead host {}: {error}", thread.id);
            std::process::exit(0)
        }
    };

    // the sandbox's $HOME scan ready before the 1st spawn
    std::thread::spawn(crate::engine::sandbox::warm);

    // after `bind`: 1 host per thread moves its space's transcripts, before its 1st resume
    crate::engine::accounts::move_transcripts_of(&thread);

    // a grant of the owner's into another space's folder ends before the 1st spawn
    let thread = crate::engine::sandbox::drop_walled_grants(thread);

    // a plan window ends: its next one starts 1 min after (agents work without the screen too)
    crate::engine::warm::watch();
    let (tx, rx) = mpsc::channel::<Input>();
    let (htx, hrx) = mpsc::channel::<(String, Out)>();
    let relay_tx = tx.clone();

    std::thread::spawn(move || relay_harness(hrx, &relay_tx));

    let accept_tx = tx.clone();
    let id = thread.id.clone();

    std::thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let tx = accept_tx.clone();
            let id = id.clone();

            std::thread::spawn(move || serve(conn, &tx, &id));
        }
    });

    let mut host = new_host(&thread, htx);

    // the build this host runs: a sweep keeps its dir while the host lives
    if let Some(build) = &host.build {
        let _ = std::fs::write(crate::engine::build::marker(&host.id), build);
    }

    crate::engine::build::sweep(&crate::engine::build::in_use());

    restore_host(&mut host, &thread, &tx);
    receive_inputs(&mut host, &rx, &tx);
    host.stop();
    drop(lock);

    std::process::exit(0)
}

fn new_host(thread: &store::Thread, htx: Sender<(String, Out)>) -> Host {
    let build = crate::engine::build::current();

    Host {
        id: thread.id.clone(),
        exe: build
            .as_ref()
            .map_or_else(crate::engine::exe, crate::engine::build::Build::exe),
        build: build.map(|build| build.id),
        build_checked: Instant::now(),
        sessions: HashMap::new(),
        asks: HashMap::new(),
        gates: HashMap::new(),
        harness_tx: htx,
        last: Instant::now(),
        stopping: false,
        subs: std::cell::RefCell::default(),
        live: HashMap::new(),
        turn_use: HashMap::new(),
        setup_running: false,
        checks_running: 0,
        queue: Vec::new(),
        later: Vec::new(),
        subagents: crate::engine::subagents::Tracker::default(),
        sub_scan: Instant::now(),
        held: Vec::new(),
        carrying: HashMap::new(),
        kid: Kid::default(),
        kids_at: Instant::now(),
        told: HashMap::new(),
        blocked: std::collections::HashSet::new(),
        repeats: HashMap::new(),
        watch: std::cell::RefCell::default(),
        inputs: None,
        claims: std::cell::RefCell::default(),
        effects: std::cell::RefCell::default(),
        resume: super::resume::Comeback::saved(&thread.resume),
        models: HashMap::new(),
    }
}

fn restore_host(host: &mut Host, thread: &store::Thread, tx: &Sender<Input>) {
    host.inputs = Some(tx.clone());
    catch_signals();
    host.close_open_turns();

    // subagents the log has open ran in a process that is gone
    let (subs, lost) = crate::engine::subagents::Tracker::from_log(&store::events(&thread.id));

    host.subagents = subs;

    for (agent, kind) in lost {
        host.log(Some(&agent), kind);
    }

    // ended subagents resumed while 0 host ran (or an older one missed it)
    if host.subagents.resumable() {
        host.scan_subs();
    }

    // the hooks of the repo change: each host start pins the worktree again
    if let (Some(work_tree), Some(branch), None) =
        (thread.worktree.clone(), thread.branch.clone(), &thread.worktree_pending)
    {
        std::thread::spawn(move || pin_branch(Path::new(&work_tree), &branch));
    }

    if thread.worktree_pending.is_some() {
        host.start_worktree(thread, tx.clone());
    } else if thread.setup.as_deref() == Some("pending") {
        host.start_setup(thread, tx.clone());
    } else if thread.pull {
        host.start_pull(thread, tx.clone());
    }

    host.restore_waiting(thread);
    host.kickoff(thread);
    host.restart_sequence_checks(&thread.agents);
}

fn receive_inputs(host: &mut Host, rx: &mpsc::Receiver<Input>, tx: &Sender<Input>) {
    loop {
        // 1 s: a signal ends the host within a second
        match rx.recv_timeout(Duration::from_secs(1)) {
            Ok(Input::Cmd(request, reply)) => {
                reply_to_command(host, &request, &reply);
            }
            Ok(Input::Subscribe(subscriber)) => host.subscribe(subscriber),
            Ok(Input::Harness(agent, output)) => host.harness(agent, output),
            Ok(Input::Setup(label, ok, out)) => host.setup_done(&label, ok, out),
            Ok(Input::Pull(ok, out)) => host.pull_done(ok, out),
            Ok(Input::Worktree(result)) => host.worktree_done(result, tx.clone()),
            Ok(Input::Claimed(claimed)) => host.claim_done(claimed),
            Ok(Input::Gate(gate)) => host.open_gate(gate),
            Ok(Input::Check(done)) => {
                host.sequence_check_done(done);
                host.deliver_later();
            }
            Ok(Input::Carried(agent)) => host.carried(&agent),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }

        // an ask that went (its turn ended, its agent left): its call gets a no
        let asks = &host.asks;

        host.gates.retain(|id, _| asks.contains_key(id));

        if host.stopping || SIGNALED.load(std::sync::atomic::Ordering::Relaxed) {
            break;
        }

        if !poll_host(host) {
            break;
        }
    }
}

/// Looked at every 10 s. False while a monitor or background command runs: the host cannot end then.
fn newer_build(host: &mut Host) -> bool {
    if host.build_checked.elapsed() < Duration::from_secs(10) {
        return false;
    }

    host.build_checked = Instant::now();

    let Some(build) = &host.build else {
        return false;
    };

    crate::engine::build::outdated(build)
        && !crate::domain::monitors::watching(&host.id, &host.sessions.keys().cloned().collect::<Vec<_>>())
}

fn relay_harness(rx: mpsc::Receiver<(String, Out)>, input_tx: &Sender<Input>) {
    for (agent, output) in rx {
        if input_tx.send(Input::Harness(agent, output)).is_err() {
            return;
        }
    }
}

fn reply_to_command(host: &mut Host, request: &Value, reply: &Sender<Value>) {
    let response = match host.cmd(request) {
        Ok(mut reply) => {
            reply["ok"] = json!(true);
            reply
        }
        Err(error) => json!({"ok": false, "error": error}),
    };

    let _ = reply.send(response);

    host.deliver_later();
}

fn poll_host(host: &mut Host) -> bool {
    // running ones: every 2 s; ended ones a message can resume: every 10 s
    let every = Duration::from_secs(if host.subagents.any() { 2 } else { 10 });

    if (host.subagents.any() || host.subagents.resumable()) && host.sub_scan.elapsed() >= every {
        host.scan_subs();
    }

    host.reap_exited();
    host.run_resumes();
    host.resend_overdue();
    host.kid_check();
    host.kids_check();
    let busy = host.sessions.values().any(|live| live.busy);

    // running subagents keep the host (and their harness process) alive; a resume waits too
    let quiet = !busy
        && !host.subagents.any()
        && !host.setup_running
        && !host.background_runs()
        && host.asks.is_empty()
        && host.resume.is_empty()
        && !host.family_waits();

    if quiet && newer_build(host) {
        eprintln!(
            "codehead host {}: a newer build: ends, the next message starts it",
            host.id
        );
        return false;
    }

    if quiet && host.last.elapsed() >= IDLE {
        // a monitor or background command runs: the host (and its harness) stays
        if !crate::domain::monitors::watching(&host.id, &host.sessions.keys().cloned().collect::<Vec<_>>()) {
            return false;
        }

        host.last = Instant::now();
    }

    // the thread was deleted: end with it
    store::thread_dir(&host.id).join("thread.json").is_file()
}
