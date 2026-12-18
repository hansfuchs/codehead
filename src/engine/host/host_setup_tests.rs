use super::*;

#[test]
pub(crate) fn a_prompt_replies_first_and_a_pending_pull_holds_the_first_turn() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base = crate::infra::fixture::temp_dir("host-pull");

    let sh = |script: &str| {
        assert!(
            std::process::Command::new("sh")
                .arg("-c")
                .arg(script)
                .current_dir(&base)
                .output()
                .unwrap()
                .status
                .success(),
            "{script}"
        );
    };

    let cfg = "git config user.email t@t && git config user.name t";

    sh(&format!(
        "git init -q --bare -b main origin.git && git clone -q origin.git a && cd a && {cfg} && git commit -q --allow-empty -m 1 && git push -q origin main"
    ));
    sh(&format!(
        "git clone -q origin.git b && cd b && {cfg} && git commit -q --allow-empty -m 2 && git push -q origin main"
    ));
    let checkout = base.join("a");
    let mut thread = store::Thread::new("pull test", "task", &checkout, vec!["nobody-agent".into()]);

    thread.pull = true;
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    verify_a_prompt_replies_first_and_a_pending_pull_holds_the_first_turn(base, &thread);

    drop(env_lock);
}

fn verify_a_prompt_replies_first_and_a_pending_pull_holds_the_first_turn(base: PathBuf, thread: &store::Thread) {
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let (tx, rx) = mpsc::channel();

    host.start_pull(thread, tx);

    // the reply comes before any delivery: the message waits in LATER
    let reply = host
        .cmd(&json!({"op": "prompt", "to": ["nobody-agent"], "text": "go"}))
        .unwrap();

    assert_eq!(reply["to"], json!(["nobody-agent"]));
    assert_eq!((host.later.len(), host.queue.len()), (1, 0));

    // after the reply: the pull still runs, so the message waits for it
    host.deliver_later();

    assert_eq!((host.later.len(), host.queue.len()), (0, 1));

    let Ok(Input::Pull(ok, out)) = rx.recv_timeout(Duration::from_secs(10)) else {
        panic!("0 pull end")
    };

    assert_eq!((ok, out.as_str()), (true, "main up to date"));

    host.pull_done(ok, out);

    assert!(!host.setup_running && host.queue.is_empty());
    assert!(!store::load(&thread.id).unwrap().pull);

    let rev = |dir: &str| {
        String::from_utf8(
            std::process::Command::new("git")
                .args(["-C", dir, "rev-parse", "HEAD"])
                .current_dir(&base)
                .output()
                .unwrap()
                .stdout,
        )
        .unwrap()
    };

    assert_eq!(rev("a"), rev("b"), "main pulled");

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(base);

    drop(harness_rx);
}

/// A repo in BASE and a kickoff thread on it with a pending worktree: (repo, branch, thread).
fn kickoff_thread(base: &Path) -> (PathBuf, String, store::Thread) {
    std::fs::create_dir_all(base).unwrap();

    assert_shell_success(
        base,
        "git init -q -b main r && cd r && git -c user.email=t@t -c user.name=t commit -q --allow-empty -m 1",
    );
    let repo = base.join("r");
    let branch = format!("kick-{}", std::process::id());
    let mut thread = store::Thread::new("kickoff test", "do the thing", &repo, vec!["nobody-agent".into()]);

    thread.kickoff = true;
    thread.worktree_pending = Some(branch.clone());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();

    (repo, branch, thread)
}

/// A new thread (`kickoff`, `worktree_pending`): the host logs the task at once, the task waits
/// for the worktree; the worktree lands in thread.json (path, branch, port), then the task goes
/// out. A failed worktree: the task goes with a note on it.
#[test]
pub(crate) fn a_kickoff_logs_the_task_and_a_pending_worktree_holds_it() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base = std::env::temp_dir().join(format!("codehead-host-kickoff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    let (repo, branch, thread) = kickoff_thread(&base);
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let (tx, rx) = mpsc::channel();

    host.start_worktree(&thread, tx.clone());
    host.kickoff(&thread);

    let prompts = |id: &str| {
        store::events(id)
            .into_iter()
            .filter(|event| matches!(&event.kind, Kind::Prompt { text, .. } if text == "do the thing"))
            .count()
    };

    assert_eq!(prompts(&thread.id), 1, "the task in the log at once");
    assert!(!store::load(&thread.id).unwrap().kickoff);
    assert_eq!(
        (host.later.len(), host.queue.len()),
        (0, 1),
        "the task waits for the worktree"
    );

    // a 2nd host start (a crash, a restart): 0 2nd copy
    host.kickoff(&store::load(&thread.id).unwrap());

    assert_eq!(prompts(&thread.id), 1);

    let Ok(Input::Worktree(created)) = rx.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 worktree end")
    };

    host.worktree_done(created, tx.clone());
    let after = store::load(&thread.id).unwrap();
    let checkout = PathBuf::from(after.worktree.clone().expect("worktree in thread.json"));

    assert!(checkout.join(".git").is_file());
    assert_eq!(
        (
            after.branch.as_deref(),
            after.worktree_pending.as_deref(),
            after.port.is_some()
        ),
        (Some(branch.as_str()), None, true)
    );

    verify_a_kickoff_logs_the_task_and_a_pending_worktree_holds_it(
        base,
        &repo,
        &branch,
        &thread,
        host,
        (tx, &rx),
        &checkout,
    );

    drop(harness_rx);
    drop(env_lock);
}

fn verify_a_kickoff_logs_the_task_and_a_pending_worktree_holds_it(
    base: PathBuf,
    repo: &Path,
    branch: &str,
    thread: &store::Thread,
    mut host: Host,
    (tx, rx): (Sender<Input>, &mpsc::Receiver<Input>),
    checkout: &Path,
) {
    assert!(
        !host.setup_running && host.queue.is_empty(),
        "the task went out (its delivery failed: 0 such agent)"
    );

    // the branch's worktree is there: a 2nd one fails, the task goes with a note
    let mut second = store::Thread::new("kickoff test 2", "again", repo, vec!["nobody-agent".into()]);

    second.worktree_pending = Some(branch.to_string());
    std::fs::create_dir_all(store::thread_dir(&second.id)).unwrap();
    second.save().unwrap();
    host.id = second.id.clone();
    host.start_worktree(&second, tx.clone());
    host.queue.push(("nobody-agent".into(), "again".into()));

    let Ok(Input::Worktree(created)) = rx.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 worktree end")
    };

    assert!(created.is_err());

    host.worktree_done(created, tx);

    assert!(
        !host.setup_running && host.queue.is_empty() && store::load(&second.id).unwrap().worktree_pending.is_none()
    );

    let failed = store::events(&second.id)
        .into_iter()
        .any(|event| matches!(&event.kind, Kind::ToolResult { id, ok: false, .. } if id == "worktree"));

    assert!(failed);

    let _ = std::process::Command::new("git")
        .args([
            "-C",
            &repo.display().to_string(),
            "worktree",
            "remove",
            "--force",
            &checkout.display().to_string(),
        ])
        .output();
    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(store::thread_dir(&second.id));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
pub(crate) fn a_pending_setup_runs_first_and_messages_wait_for_it() {
    // the data dir stays put while this runs
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let checkout = std::env::temp_dir().join(format!("codehead-host-setup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&checkout);

    std::fs::create_dir_all(checkout.join(".codehead")).unwrap();
    std::fs::write(checkout.join(".codehead/setup"), "echo installed on $CODEHEAD_PORT\n").unwrap();
    let mut thread = store::Thread::new("setup test", "task", &checkout, vec!["nobody-agent".into()]);

    thread.worktree = Some(checkout.display().to_string());
    thread.port = Some(40090);
    thread.setup = Some("pending".into());
    std::fs::create_dir_all(store::thread_dir(&thread.id)).unwrap();
    thread.save().unwrap();
    let (htx, harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);

    host.resume = thread.resume.clone().into_iter().collect();
    let (tx, rx) = mpsc::channel();

    host.start_setup(&thread, tx);

    assert!(host.setup_running);

    // a message now: it waits
    host.deliver("nobody-agent", "go").unwrap();

    assert_eq!(host.queue.len(), 1);

    let Ok(Input::Setup(label, ok, out)) = rx.recv_timeout(Duration::from_secs(10)) else {
        panic!("0 setup end")
    };

    assert_eq!(
        (label.as_str(), ok, out.trim()),
        (".codehead/setup", true, "installed on 40090")
    );

    host.setup_done(&label, ok, out);

    assert!(!host.setup_running && host.queue.is_empty());
    assert_eq!(store::load(&thread.id).unwrap().setup.as_deref(), Some("done"));

    let kinds: Vec<String> = store::events(&thread.id)
        .iter()
        .map(|event| {
            format!("{:?}", event.kind)
                .split([' ', '{', '('])
                .next()
                .unwrap()
                .to_string()
        })
        .collect();

    assert!(
        kinds.starts_with(&["Tool".to_string(), "ToolResult".to_string()]),
        "{kinds:?}"
    );

    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(checkout);

    drop(harness_rx);
    drop(env_lock);
}

fn assert_shell_success(base: &Path, script: &str) {
    assert!(
        std::process::Command::new("sh")
            .arg("-c")
            .arg(script)
            .current_dir(base)
            .output()
            .unwrap()
            .status
            .success(),
        "{script}"
    );
}

/// An unarchived thread: what its archive stashed is back in the new worktree, with the local
/// files a stash would refuse (`.env`).
#[test]
pub(crate) fn a_pending_worktree_gets_its_stashed_files_back_before_the_local_ones() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base = crate::infra::fixture::temp_dir("host-stash");
    let (repo, branch, mut thread) = kickoff_thread(&base);

    crate::infra::fixture::sh(
        &repo,
        &format!(
            "git config user.name t && git config user.email t@t \
             && echo 1 > a && echo .env > .worktreeinclude && git add . && git commit -qm 2 \
             && git branch {branch} && echo S=1 > .env && mv .env ../env \
             && echo mine > a && echo new > n"
        ),
    );
    let commit = crate::infra::git_stash::push(&repo, "codehead: before archive")
        .unwrap()
        .unwrap();

    std::fs::rename(base.join("env"), repo.join(".env")).unwrap();
    thread.stashes = vec![store::Stash {
        repo: repo.display().to_string(),
        branch,
        commit,
        own: true,
    }];
    thread.save().unwrap();

    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let (tx, rx) = mpsc::channel();

    host.start_worktree(&thread, tx.clone());

    let Ok(Input::Worktree(created)) = rx.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 worktree end")
    };

    host.worktree_done(created, tx);

    let after = store::load(&thread.id).unwrap();
    let checkout = PathBuf::from(after.worktree.clone().expect("worktree in thread.json"));

    assert_eq!(
        crate::infra::fixture::sh(&checkout, "cat a n .env && git stash list"),
        "mine\nnew\nS=1\n"
    );
    assert_eq!(after.stashes, []);

    let told = store::events(&thread.id).into_iter().any(
        |event| matches!(&event.kind, Kind::ToolResult { output, .. } if output.contains("2 uncommitted files back")),
    );

    assert!(told);

    let _ = std::fs::remove_dir_all(checkout);
    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(base);

    drop(env_lock);
}

/// A stash that does not fit the branch any more: the chat says so, the record keeps it.
#[test]
pub(crate) fn a_stash_that_stays_is_an_error_in_the_chat_and_kept_in_the_record() {
    let env_lock = crate::engine::ENV_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let base = crate::infra::fixture::temp_dir("host-stash-stays");
    let (repo, branch, mut thread) = kickoff_thread(&base);

    crate::infra::fixture::sh(
        &repo,
        "git config user.name t && git config user.email t@t \
         && echo 1 > a && git add . && git commit -qm 2 && echo mine > a",
    );

    let commit = crate::infra::git_stash::push(&repo, "codehead: before archive")
        .unwrap()
        .unwrap();

    crate::infra::fixture::sh(
        &repo,
        &format!("echo other > a && git commit -qam 3 && git branch {branch}"),
    );
    thread.stashes = vec![store::Stash {
        repo: repo.display().to_string(),
        branch,
        commit,
        own: true,
    }];
    thread.save().unwrap();

    let (htx, _harness_rx) = mpsc::channel();
    let mut host = test_host(thread.id.clone(), htx);
    let (tx, rx) = mpsc::channel();

    host.start_worktree(&thread, tx.clone());

    let Ok(Input::Worktree(created)) = rx.recv_timeout(Duration::from_secs(20)) else {
        panic!("0 worktree end")
    };

    host.worktree_done(created, tx);

    let after = store::load(&thread.id).unwrap();

    assert_eq!(after.stashes, thread.stashes);
    assert!(
        store::events(&thread.id)
            .into_iter()
            .any(|event| matches!(&event.kind, Kind::Error { message } if message.contains("stash apply")))
    );

    let _ = std::fs::remove_dir_all(after.worktree.unwrap());
    let _ = std::fs::remove_dir_all(store::thread_dir(&thread.id));
    let _ = std::fs::remove_dir_all(base);

    drop(env_lock);
}
