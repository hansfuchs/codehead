//! `codehead relay <id>`: the local stand-in of a remote thread's host; it ends when the box's host ends.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Remote, code, records, upstream};
use crate::engine::store::{self, Thread};
use crate::infra::sandbox::Tier;
use crate::infra::ssh::Target;

/// Tries to attach again after a lost link, then the relay ends (the next client call starts a new one).
const RETRIES: u32 = 5;

/// Runs the relay of thread ID until the box's host ends. Never returns.
pub(crate) fn run(id: &str) -> ! {
    let Ok(lock) = crate::engine::lock(&crate::engine::run_dir().join(format!("{id}.relay")), false) else {
        // a relay of this thread runs already
        std::process::exit(0)
    };

    let result = relay(id);

    drop(lock);

    match result {
        Ok(()) => std::process::exit(0),
        Err(error) => {
            eprintln!("codehead relay {id}: {error}");
            std::process::exit(1)
        }
    }
}

fn relay(id: &str) -> Result<(), String> {
    let thread = store::load(id).ok_or_else(|| format!("0 thread {id}"))?;
    let tier = super::tier_of(Some(&thread));
    let thread = local_worktree(thread)?;
    let (target, snapshot) = box_target(&tier, &thread)?;
    let remote = connect(&tier, target, &thread, snapshot.as_deref())?;

    store::update(id, |stored| stored.remote = Some(remote.clone()))?;

    let (mirror_tx, mirror_rx) = mpsc::channel::<()>();
    let worker_id = id.to_string();

    std::thread::spawn(move || mirror_worker(&worker_id, &mirror_rx));
    start_upstream(id, &remote, &thread)?;
    watch_owner_fields(id, &remote.target);

    let ended = attach(id, &remote, &mirror_tx, &tier);

    // the last turn's files
    let _ = mirror_now(id);

    if let Tier::Provider(name) = &tier {
        pause(name, id);
    }

    ended
}

/// Always a worktree of its own: the mirror resets it to the box's state, never the owner's main checkout.
fn local_worktree(thread: Thread) -> Result<Thread, String> {
    if thread.worktree.is_some() && thread.branch.is_some() {
        return Ok(thread);
    }

    let branch = thread
        .worktree_pending
        .clone()
        .ok_or("a remote thread needs its own worktree: start it as a new thread with a branch")?;
    let repo = PathBuf::from(&thread.dir);
    let path = crate::domain::threads::add_worktree(&repo, &branch)?;

    if let Err(error) = crate::infra::branch_pin::pin(&path, &branch) {
        eprintln!("codehead relay: pin {} to {branch}: {error}", path.display());
    }

    crate::infra::worktree_setup::copy_includes(&repo, &path);

    let port = crate::infra::worktree_setup::free_port(&store::all());

    store::update(&thread.id, |stored| {
        stored.worktree = Some(path.display().to_string());
        stored.branch = Some(branch.clone());
        stored.port = Some(port);
        stored.worktree_pending = None;
    })
}

/// The `ssh:` host, or a box the provider boots, and the setup snapshot it booted from.
fn box_target(tier: &Tier, thread: &Thread) -> Result<(Target, Option<String>), String> {
    match tier {
        Tier::Ssh(host) => Ok((Target::parse(host)?, None)),
        Tier::Provider(name) => {
            let dir = thread.work_dir();
            let source = crate::infra::sandbox::container::source(&dir, &crate::infra::config::container_image());

            let image = match source {
                crate::infra::sandbox::container::Source::Image(image)
                | crate::infra::sandbox::container::Source::Default(image) => image,
                crate::infra::sandbox::container::Source::Dockerfile { .. } => crate::infra::config::container_image(),
            };

            let snapshot = crate::engine::setup_snapshot::key_of(&dir)
                .filter(|key| crate::engine::setup_snapshot::has(&tier.label(), key));
            let job = crate::infra::providers::Job {
                thread: thread.id.clone(),
                image,
                snapshot: snapshot.clone().unwrap_or_default(),
            };

            Ok((crate::infra::providers::spawn(name, &job)?, snapshot))
        }
        _ => Err(format!("sandbox {} keeps the host on this machine", tier.label())),
    }
}

/// The box ready for THREAD: its clone, the branch pushed, the forge refs there, its host up.
fn connect(tier: &Tier, target: Target, thread: &Thread, snapshot: Option<&str>) -> Result<Remote, String> {
    let local = thread.work_dir();
    let repo = crate::domain::threads::repo_root(&local).unwrap_or_else(|| local.clone());
    let key = super::repo_key(&repo);
    let branch = thread.branch.clone().unwrap_or_default();
    let forge = code::git(&local, &["remote", "get-url", "--push", "origin"], &[]).unwrap_or_default();
    let init = parse(&crate::infra::ssh::run(
        &target,
        &["remote", "init"],
        &json!({"key": key, "forge": forge}).to_string(),
    )?)?;

    let version = init["version"].as_str().unwrap_or_default();
    if version != crate::infra::update::VERSION {
        return Err(format!(
            "the box runs codehead {version}, this machine {}: install the same version there",
            crate::infra::update::VERSION
        ));
    }

    let clone = init["clone"].as_str().unwrap_or_default().to_string();
    let box_clone = code::BoxClone::at(&target, &clone);

    code::push_branch(&local, &box_clone, &branch)?;

    // 0 forge refs yet (a repo without a remote): the box compares with HEAD
    let _ = code::push_forge_refs(&local, &box_clone, "origin");

    let up = json!({"key": key, "thread": thread, "snapshot": snapshot});
    let reply = parse(&crate::infra::ssh::run(
        &target,
        &["remote", "up", &thread.id],
        &up.to_string(),
    )?)?;

    crate::engine::auth::keep_box_key(&thread.id, reply["owner"].as_str())?;

    let old = thread.remote.as_ref();

    // a new record on the box: its log starts at 0
    let events = if reply["new"].as_bool() == Some(true) {
        0
    } else {
        old.map_or(0, |old| old.events)
    };

    Ok(Remote {
        tier: tier.label(),
        target,
        clone,
        worktree: reply["worktree"].as_str().unwrap_or_default().to_string(),
        run: init["run"].as_str().unwrap_or_default().to_string(),
        mirrored: old.and_then(|old| old.mirrored.clone()),
        events,
    })
}

/// The last JSON line of a box command's OUTPUT (a login banner above it stays out).
fn parse(output: &str) -> Result<Value, String> {
    output
        .lines()
        .rev()
        .find_map(|line| serde_json::from_str::<Value>(line.trim()).ok())
        .ok_or_else(|| format!("the box answered 0 JSON: {}", output.trim()))
}

fn start_upstream(id: &str, remote: &Remote, thread: &Thread) -> Result<(), String> {
    let mirror_id = id.to_string();

    upstream::serve(upstream::Local {
        id: id.to_string(),
        remote: remote.clone(),
        worktree: thread.work_dir(),
        mirror: Box::new(move || mirror_now(&mirror_id)),
    })
}

/// The owner's fields here (title, access …) go to the box when they change.
fn watch_owner_fields(id: &str, target: &Target) {
    let id = id.to_string();
    let target = target.clone();

    std::thread::spawn(move || {
        let mut sent = store::load(&id).map(|thread| records::owner_fields(&thread));

        loop {
            std::thread::sleep(Duration::from_secs(1));
            sent = send_owner_fields(&id, &target, sent);
        }
    });
}

/// The owner's fields of thread ID to TARGET when they differ from SENT: the fields sent now.
fn send_owner_fields(id: &str, target: &Target, sent: Option<Value>) -> Option<Value> {
    let now = store::load(id).map(|thread| records::owner_fields(&thread));
    if now == sent {
        return sent;
    }

    let input = now.clone().unwrap_or_default().to_string();

    match crate::infra::ssh::run(target, &["remote", "set", id], &input) {
        Ok(_) => now,
        Err(error) => {
            eprintln!("codehead relay {id}: {error}");
            sent
        }
    }
}

/// A link up this long resets the retry count.
const STABLE_LINK: Duration = Duration::from_mins(1);

/// The forward + the record stream, again after a lost link. Ok: the box's host ended.
fn attach(id: &str, remote: &Remote, mirror: &mpsc::Sender<()>, tier: &Tier) -> Result<(), String> {
    let mut failures = 0;

    loop {
        let linked = std::time::Instant::now();

        let ended = start_forward(id, remote).and_then(|mut forward| {
            let ended = stream(id, remote, mirror, tier);

            let _ = forward.kill();
            let _ = forward.wait();

            ended
        });

        match ended {
            Ok(true) => return Ok(()),
            Ok(false) => eprintln!("codehead relay {id}: the link to {} ended", remote.target.label()),
            Err(error) => eprintln!("codehead relay {id}: {error}"),
        }

        // a link that held a while: a new drop, not the next try of the same one
        failures = if linked.elapsed() > STABLE_LINK {
            1
        } else {
            failures + 1
        };

        if failures > RETRIES {
            return Err(format!("0 link to {} after {RETRIES} tries", remote.target.label()));
        }

        std::thread::sleep(Duration::from_secs(2u64.pow(failures)));
    }
}

/// ssh with the 2 socket forwards, up once the host socket here takes a connection.
fn start_forward(id: &str, remote: &Remote) -> Result<Child, String> {
    let local = crate::engine::host::socket(id);
    let mut child = crate::infra::ssh::forward(
        &remote.target,
        &local,
        &remote.socket(id),
        &super::upstream_socket(id),
        &remote.upstream(id),
    )
    .stdin(Stdio::null())
    .spawn()
    .map_err(|error| format!("ssh: {error}"))?;

    let started = Instant::now();

    while started.elapsed() < Duration::from_secs(20) {
        if crate::engine::client::alive(id) {
            return Ok(child);
        }

        if let Ok(Some(status)) = child.try_wait() {
            return Err(format!("ssh forward to {} exited ({status})", remote.target.label()));
        }

        std::thread::sleep(Duration::from_millis(50));
    }

    let _ = child.kill();
    let _ = child.wait();

    Err(format!(
        "ssh forward to {}: the host socket took 0 connection",
        remote.target.label()
    ))
}

/// Runs until the stream ends. Ok(true): the box's host ended (`X`); Ok(false): the link went.
fn stream(id: &str, remote: &Remote, mirror: &mpsc::Sender<()>, tier: &Tier) -> Result<bool, String> {
    let events = store::events_path(id);
    let offset = store::load(id)
        .and_then(|thread| thread.remote)
        .map_or(remote.events, |stored| stored.events)
        .to_string();
    let mut child = crate::infra::ssh::codehead(&remote.target, &["remote", "tail", id, &offset])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|error| format!("ssh: {error}"))?;

    let stdout = child.stdout.take().ok_or("ssh: 0 stdout")?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&events)
        .map_err(|error| format!("{}: {error}", events.display()))?;
    let mut ended = false;

    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        match apply_line(id, &line, &mut file) {
            Line::Ended => {
                ended = true;
                break;
            }
            Line::Mirror => {
                let _ = mirror.send(());
            }
            Line::SetupDone => {
                let _ = mirror.send(());

                snapshot_setup(id, tier);
            }
            Line::Other => {}
        }
    }

    let _ = child.kill();
    let _ = child.wait();

    Ok(ended)
}

/// What 1 line of the stream asks for.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Ended,
    /// An event after which the box's files changed (a turn ended, a tool ran): a mirror.
    Mirror,
    /// The box's setup ended well: a provider keeps its state (`setup_snapshot`).
    SetupDone,
    Other,
}

/// 1 stream LINE into the local records of thread ID (events: into FILE, byte for byte).
pub(crate) fn apply_line(id: &str, line: &str, file: &mut impl Write) -> Line {
    if line == "X" {
        return Line::Ended;
    }

    if let Some(event) = line.strip_prefix("E ") {
        if file.write_all(format!("{event}\n").as_bytes()).is_ok() {
            copied(id, event.len() as u64 + 1);
        }

        return if setup_done(event) {
            Line::SetupDone
        } else if changes_files(event) {
            Line::Mirror
        } else {
            Line::Other
        };
    }

    if let Some(record) = line.strip_prefix("T ")
        && let Ok(from_box) = serde_json::from_str::<Thread>(record)
    {
        // archived here: its line would bring back what the archive took off
        let _ = store::update(id, |local| match local.state.as_str() {
            "archived" => {}
            _ => *local = records::merged(local, &from_box),
        });
    }

    Line::Other
}

/// BYTES more of the box's events are here.
fn copied(id: &str, bytes: u64) {
    let _ = store::update(id, |local| {
        if let Some(remote) = local.remote.as_mut() {
            remote.events += bytes;
        }
    });
}

/// The event EVENT (1 JSON line) can mean new files on the box.
pub(crate) fn changes_files(event: &str) -> bool {
    let kind = serde_json::from_str::<Value>(event).ok();
    let kind = kind.as_ref().and_then(|value| value["kind"].as_str().map(String::from));

    matches!(kind.as_deref(), Some("turn_end" | "tool_result" | "shell"))
}

/// The event EVENT ends the box's setup well.
pub(crate) fn setup_done(event: &str) -> bool {
    let Ok(value) = serde_json::from_str::<Value>(event) else {
        return false;
    };

    value["kind"] == "tool_result" && value["id"] == "setup" && value["ok"] == true
}

/// After the box's setup: a provider's snapshot of it (its base commit's key), once per key.
fn snapshot_setup(id: &str, tier: &Tier) {
    let Tier::Provider(name) = tier else {
        return;
    };

    let label = tier.label();

    let Some(key) = store::load(id).and_then(|thread| crate::engine::setup_snapshot::key_of(&thread.work_dir())) else {
        return;
    };
    if crate::engine::setup_snapshot::has(&label, &key) {
        return;
    }

    let job = crate::infra::providers::Job {
        thread: id.to_string(),
        snapshot: key.clone(),
        ..Default::default()
    };
    let name = name.clone();
    let id = id.to_string();

    std::thread::spawn(move || {
        match crate::infra::providers::run(&name, crate::infra::providers::Op::Snapshot, &job) {
            Ok(_) => crate::engine::setup_snapshot::record(&label, &key),
            Err(error) => eprintln!("codehead relay {id}: {error}"),
        }
    });
}

/// Mirrors the box's worktree on each request, 1 at a time; requests within 1 s: 1 mirror.
fn mirror_worker(id: &str, requests: &mpsc::Receiver<()>) {
    while requests.recv().is_ok() {
        std::thread::sleep(Duration::from_secs(1));
        while requests.try_recv().is_ok() {}

        if let Err(error) = mirror_now(id) {
            eprintln!("codehead relay {id}: mirror: {error}");
        }
    }
}

/// 1 mirror at a time: 2 would share a temp index, here and on the box.
static MIRROR: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// The box's worktree of thread ID into the local worktree now. An archived thread has none: 0 mirror.
pub(super) fn mirror_now(id: &str) -> Result<(), String> {
    let _one = MIRROR.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = store::load(id).ok_or_else(|| format!("0 thread {id}"))?;
    let worktree = thread.worktree.as_deref().ok_or("0 worktree of its own: 0 mirror")?;
    let remote = thread.remote.clone().ok_or("0 remote")?;
    let branch = thread.branch.clone().unwrap_or_default();

    crate::infra::ssh::run(&remote.target, &["remote", "snapshot", id], "")?;

    match code::mirror(
        Path::new(worktree),
        &code::BoxClone::of(&remote),
        &branch,
        id,
        remote.mirrored.as_deref(),
    ) {
        Ok(tree) => store::update(id, |stored| {
            stored.remote = stored.remote.take().map(|remote| Remote {
                mirrored: Some(tree),
                ..remote
            });
        })
        .map(|_| ()),
        Err(code::Held::LocalEdits) => {
            Err("the local worktree has edits the box does not: 0 mirror (commit or drop them)".into())
        }
        Err(code::Held::Failed(error)) => Err(error),
    }
}

fn pause(name: &str, id: &str) {
    let job = crate::infra::providers::Job {
        thread: id.to_string(),
        ..Default::default()
    };

    if let Err(error) = crate::infra::providers::run(name, crate::infra::providers::Op::Pause, &job) {
        eprintln!("codehead relay {id}: {error}");
    }
}
