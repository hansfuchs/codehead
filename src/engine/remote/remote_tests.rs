use std::path::Path;
use std::time::Duration;

use serde_json::json;

use super::relay::{Line, apply_line, changes_files, setup_done};
use super::upstream::remote_name;
use super::{Remote, check_read, on_box, records, refuse_on_box, repo_key, start_max, start_tier};
use crate::engine::store::{self, Thread};
use crate::infra::sandbox::Tier;

fn thread() -> Thread {
    Thread {
        id: "t1".into(),
        title: "local title".into(),
        dir: "/home/me/wt/t1".into(),
        worktree: Some("/home/me/wt/t1".into()),
        branch: Some("feat".into()),
        ..Thread::default()
    }
}

fn stored(title: &str) -> Thread {
    let thread = Thread::new(title, "", Path::new("/r"), Vec::new());

    thread.save().unwrap();

    thread
}

#[test]
fn the_box_record_holds_the_box_paths_and_0_remote() {
    let mut local = thread();

    local.remote = Some(Remote::default());
    local.sandbox = Some("ssh:box".into());

    let on_box = records::for_box(&local, "/srv/wt/t1", "/srv/clone", Some(40010));

    assert_eq!(on_box.dir, "/srv/wt/t1");
    assert_eq!(on_box.repo.as_deref(), Some("/srv/clone"));
    assert_eq!(on_box.remote, None);
    assert_eq!(on_box.sandbox, None);
    assert_eq!(on_box.port, Some(40010));
}

#[test]
fn the_local_record_takes_the_box_sessions_and_keeps_its_paths() {
    let local = thread();
    let mut from_box = records::for_box(&local, "/srv/wt/t1", "/srv/clone", None);

    from_box.sessions.insert("amon".into(), "s-1".into());
    from_box.kickoff = false;
    from_box.title = "agent title".into();

    let merged = records::merged(&local, &from_box);

    assert_eq!(merged.dir, "/home/me/wt/t1");
    assert_eq!(merged.sessions.get("amon").map(String::as_str), Some("s-1"));
    assert_eq!(merged.title, "agent title");
}

#[test]
fn a_title_the_owner_set_stays_over_the_box_title() {
    let mut local = thread();

    local.owner_choices.title_set = true;
    let mut from_box = local.clone();

    from_box.title = "agent title".into();

    let merged = records::merged(&local, &from_box);

    assert_eq!(merged.title, "local title");
}

#[test]
fn the_owner_fields_reach_the_box_record() {
    let mut local = thread();

    local.title = "renamed".into();
    local.state = "done".into();
    let mut on_box = records::for_box(&thread(), "/srv/wt/t1", "/srv/clone", None);

    records::apply_owner_fields(&mut on_box, &records::owner_fields(&local));

    assert_eq!(on_box.title, "renamed");
    assert_eq!(on_box.state, "done");
}

#[test]
fn the_host_git_rpc_reads_only() {
    let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_string()).collect::<Vec<_>>();

    assert!(check_read(&args(&["diff-index", "-p", "HEAD"])).is_ok());
    assert!(check_read(&args(&["push", "origin"])).is_err());
    assert!(check_read(&args(&["diff", "--output=/tmp/x"])).is_err());
    assert!(check_read(&args(&["diff", "--no-index", "/etc/passwd", "x"])).is_err());
    assert!(check_read(&args(&["log", "--ext-diff"])).is_err());
}

#[test]
fn a_fetch_names_its_remote_else_origin() {
    let args = |list: &[&str]| list.iter().map(|arg| (*arg).to_string()).collect::<Vec<_>>();

    let named = |list: &[&str]| remote_name(list[0], &args(list));

    assert_eq!(named(&["fetch"]).unwrap(), "origin");
    assert_eq!(named(&["pull", "--rebase", "upstream", "main"]).unwrap(), "upstream");
    assert_eq!(named(&["fetch", "--depth", "1", "origin"]).unwrap(), "origin");
    assert_eq!(named(&["fetch", "-j", "4"]).unwrap(), "origin");
}

#[test]
fn stream_lines_append_events_byte_for_byte_and_ask_for_a_mirror() {
    let mut events: Vec<u8> = Vec::new();
    let turn_end = r#"{"ts":1,"agent":"amon","kind":"turn_end","cost":0.0,"input":0,"output":0,"cache_read":0,"cache_write":0,"ctx":0,"ms":0}"#;

    let mirror = apply_line("0-thread", &format!("E {turn_end}"), &mut events);
    let text = apply_line("0-thread", r#"E {"ts":2,"kind":"text","text":"hi"}"#, &mut events);
    let ended = apply_line("0-thread", "X", &mut events);

    assert_eq!(mirror, Line::Mirror);
    assert_eq!(text, Line::Other);
    assert_eq!(ended, Line::Ended);
    assert_eq!(
        String::from_utf8(events).unwrap(),
        format!("{turn_end}\n{}\n", r#"{"ts":2,"kind":"text","text":"hi"}"#)
    );
}

#[test]
fn a_good_setup_end_asks_for_a_snapshot() {
    let ok = r#"{"ts":1,"agent":"setup","kind":"tool_result","id":"setup","ok":true,"output":""}"#;
    let failed = r#"{"ts":1,"agent":"setup","kind":"tool_result","id":"setup","ok":false,"output":""}"#;

    assert!(setup_done(ok));
    assert!(!setup_done(failed));
    assert!(changes_files(failed));
    assert!(!changes_files(r#"{"ts":1,"kind":"thought","text":"…"}"#));
}

#[test]
fn a_box_path_maps_into_the_local_worktree() {
    let remote = Remote {
        worktree: "/srv/wt/t1".into(),
        run: "/run/user/1000/codehead".into(),
        ..Remote::default()
    };

    let mapped = remote.local_path(Path::new("/srv/wt/t1/src"), Path::new("/home/me/wt/t1"));
    let outside = remote.local_path(Path::new("/etc"), Path::new("/home/me/wt/t1"));

    assert_eq!(mapped.as_deref(), Some(Path::new("/home/me/wt/t1/src")));
    assert_eq!(outside, None);
    assert_eq!(remote.socket("t1"), "/run/user/1000/codehead/t1.sock");
    assert_eq!(remote.upstream("t1"), "/run/user/1000/codehead/t1.up");
}

#[test]
fn the_repo_key_is_a_name_and_differs_per_path() {
    let first = repo_key(Path::new("/home/me/my repo"));
    let second = repo_key(Path::new("/srv/my repo"));

    assert!(first.starts_with("my-repo-"));
    assert!(crate::infra::sandbox::valid_name(&first));
    assert_ne!(first, second);
}

#[test]
fn a_thread_that_ran_here_or_has_0_worktree_stays_here() {
    let ssh = Tier::Ssh("box".into());
    let fresh = thread();
    let mut ran = thread();
    let mut on_main = thread();

    ran.sessions.insert("amon".into(), "s-1".into());
    on_main.worktree = None;

    assert_eq!(start_tier(&fresh, &ssh), ssh);
    assert_eq!(start_tier(&ran, &ssh), Tier::Os);
    assert_eq!(start_tier(&on_main, &ssh), Tier::Os);
    assert_eq!(start_tier(&ran, &Tier::Container), Tier::Container);
}

#[test]
fn the_box_side_reads_whole_event_lines_only() {
    let path = std::env::temp_dir().join(format!("codehead-remote-lines-{}", std::process::id()));

    std::fs::write(&path, "{\"a\":1}\n{\"b\":2}\n{\"c\"").unwrap();
    let mut offset = 0;

    let lines = super::on_box::read_lines(&path, &mut offset);

    assert_eq!(lines, vec![json!({"a": 1}).to_string(), json!({"b": 2}).to_string()]);
    assert_eq!(offset, 16);
}

#[test]
fn the_box_offset_counts_only_the_box_lines() {
    let mut local = thread();

    local.id = "t-offset".into();
    local.remote = Some(Remote::default());
    local.save().unwrap();
    let mut events: Vec<u8> = Vec::new();
    let line = r#"{"ts":1,"kind":"text","text":"hi"}"#;

    apply_line("t-offset", &format!("E {line}"), &mut events);

    let stored = crate::engine::store::load("t-offset").and_then(|thread| thread.remote);

    assert_eq!(stored.map(|remote| remote.events), Some(line.len() as u64 + 1));
}

/// The box's host knows only its own owner key: a request to it carries that one, others carry this machine's.
#[test]
fn a_request_to_a_box_is_signed_with_the_boxs_key() {
    use crate::engine::auth::{keep_box_key, owner_key, signed};

    let ping = serde_json::json!({"op": "ping"});
    let token = |thread: &str| signed(thread, &ping)["token"].as_str().map(String::from);

    keep_box_key("box-key-thread", Some("key-of-the-box")).unwrap();

    assert_eq!(token("box-key-thread").as_deref(), Some("key-of-the-box"));
    assert_eq!(token("box-key-other"), owner_key());

    keep_box_key("box-key-thread", None).unwrap();

    assert_eq!(token("box-key-thread"), owner_key());
}

/// The owner took access away while the relay was down: the box has it before its host starts.
#[test]
fn the_box_record_takes_the_owners_fields_at_each_start() {
    let mut local = stored("box-fields");
    let id = local.id.clone();

    store::update(&id, |record| record.unsandboxed = vec!["ada".into()]).unwrap();
    local.title = "after".into();
    local.unsandboxed = Vec::new();

    let new = on_box::box_record(&local, Path::new("/box/tree"), Path::new("/box/clone"), None).unwrap();
    let on_box_now = store::load(&id).unwrap();

    assert!(!new);
    assert_eq!((on_box_now.title.as_str(), on_box_now.unsandboxed.len()), ("after", 0));

    std::fs::remove_dir_all(store::thread_dir(&id)).unwrap();

    assert!(on_box::box_record(&local, Path::new("/box/tree"), Path::new("/box/clone"), None).unwrap());
    assert_eq!(store::load(&id).unwrap().dir, "/box/tree");
}

/// Fields only this machine writes never come back from the box; an archived thread takes 0 line of it.
#[test]
fn a_box_line_keeps_the_archive_and_the_sandbox_choice() {
    let mut local = thread();
    let mut from_box = thread();

    local.archived_tip = Some("abc".into());
    from_box.unsandboxed = vec!["ada".into()];

    let both = records::merged(&local, &from_box);

    assert_eq!(both.archived_tip.as_deref(), Some("abc"));
    assert_eq!(both.unsandboxed, local.unsandboxed);

    let archived = stored("box-archived");

    store::update(&archived.id, |record| record.state = "archived".into()).unwrap();
    from_box.setup = Some("pending".into());
    let line = format!("T {}", serde_json::to_string(&from_box).unwrap());

    apply_line(&archived.id, &line, &mut Vec::new());

    assert_eq!(store::load(&archived.id).unwrap().setup, None);
}

/// A box made again: its log is shorter than what was copied, the stream starts at 0.
#[test]
fn a_shorter_box_log_is_read_from_its_start() {
    let path = crate::infra::fixture::temp_dir("box-log").join("events.jsonl");
    let mut offset = 5000;

    std::fs::write(&path, "one\ntwo\n").unwrap();

    assert_eq!(on_box::read_lines(&path, &mut offset), ["one", "two"]);
    assert_eq!(offset, 8);
}

#[test]
fn a_repo_name_without_ascii_letters_still_gives_a_tag() {
    assert!(repo_key(Path::new("/r/проект")).starts_with("repo-"));
}

/// The owner never sees a draft or a comment that an agent writes on a box: the tool says so.
#[test]
fn drafts_and_review_are_refused_on_a_box() {
    assert!(refuse_on_box("thread_create", "").is_err());
    assert!(refuse_on_box("review", "comment").is_err());
    assert!(refuse_on_box("send", "").is_ok());
}

/// A provider boots a box first: up to 10 min, then the connect.
#[test]
fn a_provider_gets_the_time_its_boot_may_take() {
    let started = |label: &str| {
        let thread = stored("box-wait");

        store::update(&thread.id, |record| record.sandbox = Some(label.into())).unwrap();
        start_max(&thread.id)
    };

    assert!(started("provider:e2b").unwrap() > Duration::from_mins(10));
    assert_eq!(started("ssh:box"), Some(Duration::from_secs(90)));
    assert_eq!(started("os"), None);
}
