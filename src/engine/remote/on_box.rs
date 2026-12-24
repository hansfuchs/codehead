//! `codehead remote <op>` on the box, called by the relay over ssh: stdin JSON, stdout JSON or a stream.

use std::io::{BufRead, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};

use super::{code, records};
use crate::engine::store;

/// `codehead remote ARGS`: never returns.
pub(crate) fn main(args: &[String]) -> ! {
    let arg = |i: usize| args.get(i).map_or("", String::as_str);

    let result = match arg(0) {
        "init" => read_input().and_then(|input| init(&input)),
        "up" => read_input().and_then(|input| up(arg(1), &input)),
        "tail" => tail(arg(1), arg(2).parse().unwrap_or(0)),
        "set" => read_input().and_then(|input| set(arg(1), &input)),
        "snapshot" => snapshot(arg(1)),
        other => Err(format!("codehead remote: unknown op {other:?}")),
    };

    match result {
        Ok(value) => {
            println!("{value}");
            std::process::exit(0)
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1)
        }
    }
}

fn read_input() -> Result<Value, String> {
    let mut text = String::new();

    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| format!("stdin: {error}"))?;

    serde_json::from_str(&text).map_err(|error| format!("stdin: {error}"))
}

/// The box's dir of remote threads: clones under it.
fn remote_dir() -> PathBuf {
    crate::engine::data_dir().join("remote")
}

/// The clone of KEY: letters, digits, `-`, `_` only (a path part).
fn clone_dir(key: &str) -> Result<PathBuf, String> {
    if !crate::infra::sandbox::valid_name(key) {
        return Err(format!("repo key {key:?}: not a name"));
    }

    Ok(remote_dir().join(key))
}

fn init(input: &Value) -> Result<Value, String> {
    let clone = clone_dir(input["key"].as_str().unwrap_or_default())?;

    code::init_clone(&clone, input["forge"].as_str().unwrap_or_default())?;

    Ok(json!({
        "clone": clone,
        "run": crate::engine::run_dir(),
        "version": crate::infra::update::VERSION,
    }))
}

/// A thread id: a path part, 0 dots.
fn valid_id(id: &str) -> Result<(), String> {
    if crate::infra::sandbox::valid_name(id) {
        Ok(())
    } else {
        Err(format!("thread id {id:?}: not an id"))
    }
}

fn up(id: &str, input: &Value) -> Result<Value, String> {
    valid_id(id)?;

    let local: store::Thread =
        serde_json::from_value(input["thread"].clone()).map_err(|error| format!("thread: {error}"))?;
    let clone = clone_dir(input["key"].as_str().unwrap_or_default())?;
    let branch = local.branch.clone().ok_or("the thread has 0 branch")?;
    let checkout = crate::engine::data_dir().join("worktrees").join(id);

    code::add_worktree(&clone, &checkout, &branch)?;

    // the forge refs the relay pushed: origin/main for the changes view's base
    let _ = code::git(&checkout, &["fetch", "-q", "origin"], &[]);

    let new = box_record(&local, &checkout, &clone, input["snapshot"].as_str())?;

    start_host(id)?;

    Ok(json!({
        "socket": crate::engine::host::socket(id),
        "worktree": checkout,
        "new": new,
        // the relay's machine signs with it: this host takes 0 other owner
        "owner": crate::engine::auth::owner_key(),
    }))
}

/// The box's record of LOCAL, made or brought up to the owner's fields before its host starts. Ok(true): made now.
pub(super) fn box_record(
    local: &store::Thread,
    checkout: &Path,
    clone: &Path,
    snapshot: Option<&str>,
) -> Result<bool, String> {
    if store::load(&local.id).is_some() {
        let fields = records::owner_fields(local);

        store::update(&local.id, |thread| records::apply_owner_fields(thread, &fields))?;

        return Ok(false);
    }

    let port = crate::infra::worktree_setup::free_port(&store::all());
    let mut thread = records::for_box(
        local,
        &checkout.display().to_string(),
        &clone.display().to_string(),
        Some(port),
    );

    // booted from a setup snapshot: only the resume script runs (`setup_snapshot`)
    let snapshot = snapshot.filter(|key| !key.is_empty());
    let kind = if snapshot.is_some() { "resume" } else { "setup" };

    thread.setup_image = snapshot.map(String::from);
    thread.setup = crate::infra::worktree_setup::script(checkout, kind).map(|_| "pending".into());
    thread.save()?;

    Ok(true)
}

/// Its harnesses run in the box's OS sandbox: `os`, even when the box's own settings move hosts.
fn start_host(id: &str) -> Result<(), String> {
    let tier = crate::infra::sandbox::tier();

    // SAFETY: a short-lived command, 1 thread: 0 reader of the env runs at the same time.
    unsafe {
        std::env::set_var(super::MARK, "1");

        if tier.moves_host() {
            std::env::set_var("CODEHEAD_SANDBOX", "os");
        }
    }

    crate::engine::client::ensure(id)
}

fn set(id: &str, input: &Value) -> Result<Value, String> {
    valid_id(id)?;
    store::update(id, |thread| records::apply_owner_fields(thread, input))?;

    Ok(json!({"ok": true}))
}

fn snapshot(id: &str) -> Result<Value, String> {
    valid_id(id)?;

    let thread = store::load(id).ok_or_else(|| format!("0 thread {id} on this box"))?;
    let (head, snapshot) = code::snapshot(&thread.work_dir(), id)?;

    Ok(json!({"head": head, "snapshot": snapshot}))
}

/// A host that is down this long: ended (a restart takes < 1 s).
const GONE: Duration = Duration::from_secs(5);

/// The stream of thread ID's records from byte OFFSET of its events, until its host ended.
fn tail(id: &str, offset: u64) -> Result<Value, String> {
    valid_id(id)?;

    let mut out = std::io::stdout().lock();
    let mut reader = Events::open(id, offset);
    let mut stamp: Option<SystemTime> = None;
    let mut down_since: Option<Instant> = None;

    loop {
        let lines = reader.read();
        let changed = record_stamp(id);
        let mut text = String::new();

        for line in lines {
            text.push_str("E ");
            text.push_str(&line);
            text.push('\n');
        }

        if changed != stamp {
            stamp = changed;
            let record = serde_json::to_string(&store::load(id)).unwrap_or_default();

            text.push_str("T ");
            text.push_str(&record);
            text.push('\n');
        }

        // the reader went (the relay ended): stop
        if !text.is_empty() && (out.write_all(text.as_bytes()).is_err() || out.flush().is_err()) {
            return Ok(json!("gone"));
        }

        down_since = if crate::engine::client::alive(id) {
            None
        } else {
            down_since.or_else(|| Some(Instant::now()))
        };

        if down_since.is_some_and(|since| since.elapsed() > GONE) {
            let _ = writeln!(out, "X");

            return Ok(json!("ended"));
        }

        std::thread::sleep(Duration::from_millis(150));
    }
}

fn record_stamp(id: &str) -> Option<SystemTime> {
    std::fs::metadata(store::thread_dir(id).join("thread.json"))
        .and_then(|meta| meta.modified())
        .ok()
}

/// Whole lines of a thread's events from a byte offset (a line without its `\n` waits).
struct Events {
    path: PathBuf,
    offset: u64,
}

impl Events {
    fn open(id: &str, offset: u64) -> Events {
        Events {
            path: store::events_path(id),
            offset,
        }
    }

    fn read(&mut self) -> Vec<String> {
        read_lines(&self.path, &mut self.offset)
    }
}

/// The whole lines of PATH from OFFSET; OFFSET moves past them.
pub(crate) fn read_lines(path: &Path, offset: &mut u64) -> Vec<String> {
    let Ok(mut file) = std::fs::File::open(path) else {
        return Vec::new();
    };

    // a shorter log: another one (the box was made again), all of it is new
    if file.metadata().is_ok_and(|meta| meta.len() < *offset) {
        *offset = 0;
    }

    if file.seek(SeekFrom::Start(*offset)).is_err() {
        return Vec::new();
    }

    let mut lines = Vec::new();
    let mut reader = std::io::BufReader::new(file);
    let mut line = String::new();

    while reader.read_line(&mut line).is_ok_and(|read| read > 0) {
        if !line.ends_with('\n') {
            break;
        }

        *offset += line.len() as u64;
        lines.push(line.trim_end_matches('\n').to_string());
        line.clear();
    }

    lines
}
