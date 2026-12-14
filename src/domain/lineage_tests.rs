use super::*;
use std::path::Path;

fn thread(id: &str, parent: Option<&str>, created: u64) -> Thread {
    let mut thread = Thread::new(id, "task", Path::new("/tmp"), Vec::new());

    thread.id = id.into();
    thread.parent = parent.map(String::from);
    thread.created = created;
    thread
}

fn lookup(all: &[Thread]) -> impl Fn(&str) -> Option<Thread> + '_ {
    |id| all.iter().find(|other| other.id == id).cloned()
}

#[test]
fn an_older_thread_finds_its_root_up_its_parents() {
    let all = [
        thread("a", None, 1),
        thread("b", Some("a"), 2),
        thread("c", Some("b"), 3),
    ];

    let roots: Vec<String> = all.iter().map(|one| root(one, lookup(&all))).collect();

    assert_eq!(roots, ["a", "a", "a"]);
}

#[test]
fn a_saved_chain_wins_and_a_gone_parent_stays_the_root() {
    let mut saved = thread("c", Some("b"), 3);

    saved.chain = Some("x".into());

    let orphan = thread("d", Some("gone"), 4);

    assert_eq!(root(&saved, |_| None), "x");
    assert_eq!(root(&orphan, |_| None), "gone");
}

#[test]
fn a_parent_cycle_ends() {
    let all = [thread("a", Some("b"), 1), thread("b", Some("a"), 2)];

    assert_eq!(root(&all[0], lookup(&all)), "a");
}

#[test]
fn members_are_the_chain_oldest_first_without_sub_threads() {
    let mut sub = thread("s", Some("a"), 5);

    sub.of = Some("a".into());

    let mut fork = thread("f", Some("a"), 4);

    fork.relation = Some(BRANCH.into());

    let all = [
        thread("b", Some("a"), 2),
        thread("a", None, 1),
        thread("z", None, 3),
        fork,
        sub,
    ];

    let ids: Vec<String> = members_in(&all, &all[0]).into_iter().map(|one| one.id).collect();

    assert_eq!(ids, ["a", "b", "f"]);
    assert_eq!(relation_of(&all[3]), Some(BRANCH));
    assert_eq!(relation_of(&all[0]), Some(HANDOFF), "older threads: handoff");
    assert_eq!(relation_of(&all[1]), None);
}

#[test]
fn a_branch_log_holds_only_its_own_events() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let old = Thread::new("spike", "task", Path::new("/tmp"), vec!["ada".into()]);

    old.save().unwrap();

    let mut copied = store::Event::new(
        Some("ada"),
        store::Kind::Text {
            text: "old plan".into(),
        },
    );

    copied.ts = 10;
    store::append(&old.id, &copied).unwrap();

    let mut fork = store::fork(&old.id).unwrap();
    let mut own = store::Event::new(
        Some("ada"),
        store::Kind::Text {
            text: "new plan".into(),
        },
    );

    own.ts = fork.created + 1;
    store::append(&fork.id, &own).unwrap();
    fork = store::load(&fork.id).unwrap();

    let text = logs(&[fork.clone()]);

    assert_eq!(
        (fork.parent.as_deref(), relation_of(&fork), fork.chain.as_deref()),
        (Some(old.id.as_str()), Some(BRANCH), Some(old.id.as_str()))
    );
    assert!(text.contains("new plan") && !text.contains("old plan"), "{text}");
}

/// Live: `CODEHEAD_THREAD`=<id> `READ_QUESTION`=<text> cargo test `thread_read_live` -- --ignored --nocapture
#[test]
#[ignore = "requires a live Claude harness"]
fn thread_read_live() {
    let id = std::env::var("CODEHEAD_THREAD").unwrap();
    let question = std::env::var("READ_QUESTION").unwrap();
    let thread = store::load(&id).unwrap();
    let sources: Vec<Thread> = members(&thread).into_iter().filter(|other| other.id != id).collect();
    let answer = read(&id, None, &question).unwrap();

    println!("{answer}");
    println!(
        "logs read: ~{} tokens, answer: ~{} tokens",
        logs(&sources).len() / 4,
        answer.len() / 4
    );
}

#[test]
fn the_read_logs_keep_tool_output_cut_and_the_handoff_log_none() {
    let _env = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let thread = Thread::new("rtk", "task", Path::new("/tmp"), vec!["ada".into()]);

    thread.save().unwrap();

    let long = format!("rtk init -g --codex\n{}", "x".repeat(2000));
    let output = store::Kind::ToolResult {
        id: "t1".into(),
        ok: true,
        output: long,
    };

    store::append(&thread.id, &store::Event::new(Some("ada"), output)).unwrap();

    let read = logs(std::slice::from_ref(&thread));

    assert!(
        read.contains("    rtk init -g --codex") && read.contains(" …"),
        "{read}"
    );
    assert!(read.len() < 1000, "cut to 600 chars");
    assert!(!super::super::handoff::transcript(&thread.id).contains("rtk init"));
}

#[test]
fn a_search_lists_each_matching_thread_once_best_first() {
    let msgs = vec![
        crate::domain::search::Msg::new("t1", "proxy: 1 process", "ada", 1, "the proxy allowlist"),
        crate::domain::search::Msg::new("t1", "proxy: 1 process", "owner", 2, "proxy allowlist again"),
        crate::domain::search::Msg::new("t2", "menu: search", "bob", 3, "an allowlist for the menu"),
        crate::domain::search::Msg::new("t3", "docs", "bob", 4, "nothing here"),
    ];

    let reply = super::search_lines(&msgs, "allowlist");

    assert_eq!(reply.matches("- t1 ·").count(), 1);
    assert!(reply.contains("- t2 · menu: search · bob: an allowlist"));
    assert!(!reply.contains("t3"));
    assert!(super::search_lines(&msgs, "zebra").starts_with("0 threads"));
}

fn saved_in(space: Option<&str>, title: &str, parent: Option<&str>) -> Thread {
    let mut thread = Thread::new(title, "task", Path::new("/tmp"), Vec::new());

    thread.space = space.map(String::from);
    thread.parent = parent.map(String::from);
    thread.save().unwrap();
    thread
}

#[test]
fn read_refuses_a_thread_of_another_space_and_names_the_rule_only() {
    let personal = saved_in(Some("personal"), "secret: personal plans", None);
    let work = saved_in(Some("work"), "work task", None);

    let refused = read(&work.id, Some(&personal.id), "what happened?").unwrap_err();

    assert!(refused.contains("a thread reads its own space only"), "{refused}");
    assert!(!refused.contains("secret") && !refused.contains("/tmp"), "{refused}");
}

#[test]
fn read_leaves_chain_members_of_another_space_out() {
    let personal = saved_in(Some("personal"), "personal root", None);
    let work = saved_in(Some("work"), "work child", Some(&personal.id));

    let refused = read(&work.id, None, "what happened?").unwrap_err();

    assert!(
        refused.starts_with("0 other threads in this thread's chain"),
        "{refused}"
    );
}
