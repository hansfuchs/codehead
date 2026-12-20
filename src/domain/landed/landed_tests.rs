use super::*;
use crate::infra::fixture::sh;

/// A remote, its clone (main checkout) and a worktree on branch `feat` with 1 commit.
fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf) {
    let base = std::env::temp_dir().join(format!("ch-landed-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();
    sh(
        &base,
        "git init -q --bare -b main o.git && git clone -q o.git r 2>/dev/null && cd r && printf 'a\\nb\\nc\\n' > f && git add f && git commit -q -m 1 && git push -q origin main && git remote set-head origin main",
    );
    let repo = base.join("r");
    let checkout = base.join("w");

    sh(
        &repo,
        "git worktree add -q -b feat ../w && cd ../w && echo d >> f && git commit -q -am feat",
    );

    (base, repo, checkout)
}

fn land(dir: &Path, prs: &[PrSeen]) -> Land {
    checkout(dir, None, true, prs, &mut Seen::new())
}

fn pr(state: State, oid: &str) -> PrSeen {
    PrSeen {
        label: "r#7".into(),
        state,
        head: "feat".into(),
        head_oid: oid.into(),
    }
}

/// The path of a branch: dirty → unpushed → pushed → PR open → squash merged on the remote:
/// shipped. The main checkout: on main (dirty or not); a dir without git: 0 code.
#[test]
fn a_branch_goes_from_open_to_shipped() {
    let (base, repo, work_tree) = setup("path");

    assert_eq!(land(&repo, &[]), Land::Main, "main checkout");

    sh(&repo, "echo x > loose.txt");

    assert_eq!(land(&repo, &[]), Land::Main, "main checkout, dirty");

    sh(&repo, "rm loose.txt");

    assert!(!Land::Main.open());
    assert_eq!(land(&base, &[]), Land::NoCode, "0 git");

    // a new thread's branch, 0 commit yet: 0 code (not shipped); a branch made at commits
    // not in the base (a colleague's, fetched): open
    sh(&repo, "git worktree add -q -b fresh ../f && git branch theirs feat");

    assert_eq!(land(&base.join("f"), &[]), Land::NoCode);
    assert_eq!(
        checkout(&repo, Some("theirs"), false, &[], &mut Seen::new()),
        Land::Unpushed(1)
    );

    sh(&work_tree, "echo x > new.txt");

    assert_eq!(land(&work_tree, &[]), Land::Dirty(1));

    sh(&work_tree, "rm new.txt && echo e >> f && git commit -q -am 2nd");

    assert_eq!(land(&work_tree, &[]), Land::Unpushed(2));

    sh(&work_tree, "git push -q origin feat");

    assert_eq!(land(&work_tree, &[]), Land::Unmerged);

    let head = oid(&work_tree, "HEAD").unwrap();

    assert_eq!(land(&work_tree, &[pr(State::Open, &head)]), Land::PrOpen("r#7".into()));
    assert!(Land::PrOpen("r#7".into()).open() && !Land::Landed.open());

    // squash merge of the 2 commits on the remote: 1 other commit, same content (0 cherry
    // match: the merge-tree check finds it)
    sh(
        &base,
        "git clone -q o.git s 2>/dev/null && cd s && printf 'd\\ne\\n' >> f && git commit -q -am squash && git push -q origin main",
    );
    sh(&repo, "git fetch -q origin");

    assert_eq!(land(&work_tree, &[pr(State::Merged, &head)]), Land::Landed);
    assert_eq!(land(&work_tree, &[]), Land::Landed, "content check alone: squash found");

    std::fs::remove_dir_all(&base).unwrap();
}

/// A local merge into main: open until main is pushed, shipped in a repo without a remote. A
/// closed PR, branch as at the
/// close: abandoned; a new commit after the close: unpushed.
#[test]
fn local_merge_ships_with_the_push_closed_pr_abandons() {
    let (base, repo, worktree) = setup("local");

    sh(&repo, "git merge -q --no-ff -m m feat");

    assert_eq!(land(&worktree, &[]), Land::LocalBase(1));
    assert!(Land::LocalBase(1).open());

    sh(&repo, "git push -q origin main");

    assert_eq!(land(&worktree, &[]), Land::Landed);

    sh(&repo, "git remote remove origin");

    assert_eq!(
        land(&worktree, &[]),
        Land::Landed,
        "0 remote: the local base is the base"
    );

    let (base2, _, wt2) = setup("closed");

    sh(&wt2, "git push -q origin feat");
    let head = oid(&wt2, "HEAD").unwrap();

    assert_eq!(land(&wt2, &[pr(State::Closed, &head)]), Land::Abandoned("r#7".into()));
    assert!(!Land::Abandoned("r#7".into()).open());

    sh(&wt2, "echo e >> f && git commit -q -am more");

    assert_eq!(land(&wt2, &[pr(State::Closed, &head)]), Land::Unpushed(1));

    // a merged PR, new commits after the merge: open (the old archive offer's bug)
    sh(&wt2, "git push -q origin feat");

    assert_eq!(land(&wt2, &[pr(State::Merged, &head)]), Land::Unmerged);

    std::fs::remove_dir_all(&base).unwrap();
    std::fs::remove_dir_all(&base2).unwrap();
}

/// Stale: 0 code, agents not done, idle 3+ days; the days left to the auto-archive.
#[test]
fn stale_after_three_days_archived_after_thirty() {
    let (now, day) = (100 * DAY_MS, DAY_MS);

    assert!(stale(Some(&Land::NoCode), false, now - 3 * day - 1, now));
    assert!(!stale(Some(&Land::NoCode), false, now - 2 * day, now), "recent");
    assert!(!stale(Some(&Land::NoCode), true, now - 9 * day, now), "done: shipped");
    assert!(
        stale(Some(&Land::Main), true, now - 3 * day - 1, now),
        "on main, done: stale"
    );
    assert!(!stale(Some(&Land::Main), false, now - 2 * day, now), "on main, recent");
    assert!(
        !stale(Some(&Land::Unpushed(1)), false, now - 9 * day, now),
        "code: open"
    );
    assert!(!stale(None, false, 0, now), "0 state read");
    assert_eq!(archive_in_days(now - 5 * day - 1, now), 25);
    assert_eq!(archive_in_days(now - 31 * day, now), 0);
}

/// A thread: the worst of its checkouts; archived: its kept branch in the repo, 0 dirty read.
#[test]
fn thread_takes_the_worst_checkout() {
    let (base, repo, worktree) = setup("thread");
    let mut open = store::Thread::new("t", "x", &repo, vec!["ada".into()]);

    assert_eq!(thread(&open, &[], &mut Seen::new()), Land::Main, "on main");

    open.checkouts.push(store::Checkout {
        dir: worktree.display().to_string(),
        branch: Some("feat".into()),
    });

    assert_eq!(thread(&open, &[], &mut Seen::new()), Land::Unpushed(1));

    let mut archived = store::Thread::new("a", "x", &repo, vec!["ada".into()]);

    archived.state = "archived".into();
    archived.repo = Some(repo.display().to_string());
    archived.worktree_pending = Some("feat".into());
    sh(&worktree, "echo x > new.txt");

    assert_eq!(
        thread(&archived, &[], &mut Seen::new()),
        Land::Unpushed(1),
        "archived: 0 dirty read"
    );

    std::fs::remove_dir_all(&base).unwrap();
}

/// Dirty checkouts: the thread's count is their sum (the changes view's branch counts); each
/// checkout keeps its own state.
#[test]
fn a_thread_sums_the_dirty_files_of_its_checkouts() {
    let (base, repo, work_tree) = setup("sum");
    let threads = base.join("threads");
    let other = base.join("w2");

    sh(&repo, "git worktree add -q -b feat2 ../w2");
    sh(&work_tree, "echo x > a.txt");
    sh(&other, "echo x > b.txt && echo y > c.txt");

    let mut thread = store::Thread::new("s", "x", &repo, vec!["ada".into()]);

    for (dir, branch) in [(&work_tree, "feat"), (&other, "feat2")] {
        thread.checkouts.push(store::Checkout {
            dir: dir.display().to_string(),
            branch: Some(branch.into()),
        });
    }

    assert_eq!(thread_land(&thread), Land::Dirty(3));

    std::fs::create_dir_all(threads.join(&thread.id)).unwrap();
    std::fs::write(
        threads.join(&thread.id).join("thread.json"),
        serde_json::to_vec(&thread).unwrap(),
    )
    .unwrap();

    let mut worker = Worker::new(threads);

    worker.init();

    assert_eq!(of(&thread.id), Some(Land::Dirty(3)));

    let lands = checkouts_of(&thread.id);

    let of_dir = |dir: &Path| {
        lands
            .iter()
            .find(|(land_dir, _)| Path::new(land_dir) == dir)
            .map(|(_, land)| land.clone())
    };

    assert_eq!(of_dir(&work_tree), Some(Land::Dirty(1)));
    assert_eq!(of_dir(&other), Some(Land::Dirty(2)));

    std::fs::remove_dir_all(&base).unwrap();
}

fn thread_land(thread: &store::Thread) -> Land {
    super::thread(thread, &[], &mut Seen::new())
}

/// The worker reads only what a topic names: a work tree edit → dirty, a git dir change →
/// refs (a commit, a push); an own action's expected state shows at once.
#[test]
fn worker_reads_what_a_topic_names() {
    let (base, repo, work_tree) = setup("worker");
    let threads = base.join("threads");
    let mut thread = store::Thread::new("w", "x", &repo, vec!["ada".into()]);

    thread.checkouts.push(store::Checkout {
        dir: work_tree.display().to_string(),
        branch: Some("feat".into()),
    });
    std::fs::create_dir_all(threads.join(&thread.id)).unwrap();
    std::fs::write(
        threads.join(&thread.id).join("thread.json"),
        serde_json::to_vec(&thread).unwrap(),
    )
    .unwrap();

    let mut worker = Worker::new(threads.clone());

    worker.init();

    assert_eq!(of(&thread.id), Some(Land::Unpushed(1)));

    let (top, common, _) = crate::infra::watch::git_dirs(&work_tree).unwrap();
    let (top, common) = (canon(&top), canon(&common));

    sh(&work_tree, "echo x > new.txt");
    let ids = worker.apply(vec![In::Bus(Topic::Work(top.clone()))]);

    assert!(worker.publish(&ids));
    assert_eq!(of(&thread.id), Some(Land::Dirty(1)), "edit: status only");

    sh(&work_tree, "git add new.txt && git commit -q -m 2");
    let ids = worker.apply(vec![
        In::Bus(Topic::Git(common.clone(), bus::Git::All)),
        In::Bus(Topic::Work(top.clone())),
    ]);

    worker.publish(&ids);

    assert_eq!(of(&thread.id), Some(Land::Unpushed(2)), "commit");

    sh(&work_tree, "git push -q origin feat");
    let ids = worker.apply(vec![In::Bus(Topic::Git(common.clone(), bus::Git::All))]);

    worker.publish(&ids);

    assert_eq!(of(&thread.id), Some(Land::Unmerged), "push");

    // another repo's change: 0 read, 0 change
    assert_eq!(
        worker.apply(vec![In::Bus(Topic::Git(
            PathBuf::from("/elsewhere/.git"),
            bus::Git::All
        ))]),
        [] as [std::string::String; 0]
    );

    // optimistic: at once; a refresh puts the truth back
    set(&thread.id, Land::Unpushed(9));

    assert_eq!(of(&thread.id), Some(Land::Unpushed(9)));

    let ids = worker.apply(vec![In::Refresh(thread.id.clone())]);

    worker.publish(&ids);

    assert_eq!(of(&thread.id), Some(Land::Unmerged));

    std::fs::remove_dir_all(&base).unwrap();
}

/// A thread on main, its change committed there: open until the push, which reaches the worker as
/// a topic of the remote branch.
#[test]
fn a_thread_on_main_ships_with_the_push() {
    let (base, repo, _) = setup("main-push");
    let threads = base.join("threads");
    let mut thread = store::Thread::new("m", "x", &repo, vec!["ada".into()]);
    let dir = threads.join(&thread.id);

    // a commit's time has whole seconds: one in the thread's 1st second would read as older
    thread.created -= 1000;
    sh(&repo, "echo e >> f && git commit -q -am mine");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("thread.json"), serde_json::to_vec(&thread).unwrap()).unwrap();
    std::fs::write(
        dir.join("commits.json"),
        serde_json::to_vec(&[oid(&repo, "HEAD").unwrap()]).unwrap(),
    )
    .unwrap();

    let mut worker = Worker::new(threads);

    worker.init();

    assert_eq!(of(&thread.id), Some(Land::LocalBase(1)));

    let common = canon(&crate::infra::watch::git_dirs(&repo).unwrap().1);

    sh(&repo, "git push -q origin main");
    let ids = worker.apply(vec![In::Bus(Topic::Git(common, bus::Git::Remote("main".into())))]);

    worker.publish(&ids);

    assert_eq!(of(&thread.id), Some(Land::Landed));

    std::fs::remove_dir_all(&base).unwrap();
}

/// The auto-archive takes a thread with 0 code idle for 30+ days; with the owner's mark: never.
/// A mark in thread.json reaches the worker's record.
#[test]
fn the_auto_archive_leaves_a_marked_thread() {
    let base = std::env::temp_dir().join(format!("codehead-landed-mark-{}", std::process::id()));
    let mut worker = Worker::new(base.join("threads"));
    let mut idle = store::Thread::new("idle", "x", &base, vec!["ada".into()]);
    let mut kept = store::Thread::new("kept", "x", &base, vec!["ada".into()]);

    kept.owner_choices.mark = Some(store::Mark {
        state: store::MarkState::Open,
        at: 1,
    });

    for thread in [&mut idle, &mut kept] {
        thread.updated = 1;
        thread.save().unwrap();
        worker.threads.insert(thread.id.clone(), thread.clone());
    }

    super::landed_worker::auto_archive(&mut worker);

    assert_eq!(store::load(&idle.id).unwrap().state, "archived");
    assert_eq!(store::load(&kept.id).unwrap().state, "open");

    let threads = base.join("threads");

    idle.state = "open".into();
    idle.owner_choices.mark = kept.owner_choices.mark;
    std::fs::create_dir_all(threads.join(&idle.id)).unwrap();
    std::fs::write(
        threads.join(&idle.id).join("thread.json"),
        serde_json::to_vec(&idle).unwrap(),
    )
    .unwrap();
    worker.threads.get_mut(&idle.id).unwrap().state = "open".into();
    worker.apply(vec![In::Bus(Topic::Thread(idle.id.clone(), bus::Part::Meta))]);

    assert_eq!(worker.threads[&idle.id].owner_choices.mark, kept.owner_choices.mark);

    let _ = store::delete(&idle.id);
    let _ = store::delete(&kept.id);
    let _ = std::fs::remove_dir_all(&base);
}

/// Dirty count: a subagent's worktree and a nested repo inside the checkout, temp files of
/// atomic writes: 0; each real untracked file and edit: 1.
#[test]
fn nested_worktrees_and_temp_files_are_not_dirty() {
    let dir = std::env::temp_dir().join(format!("ch-landed-nested-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q -b main && echo a > a.txt && git add -A && git commit -qm init \
         && git worktree add -q -b sub .claude/worktrees/agent-1 && mkdir -p vendor/lib && git -C vendor/lib init -q \
         && echo t > a.txt.tmp.4821.0123456789ab",
    );

    assert_eq!(dirty_count(&dir), 0);

    sh(&dir, "echo b >> a.txt && mkdir -p docs && echo n > docs/new.md");

    assert_eq!(dirty_count(&dir), 2);

    let _ = std::fs::remove_dir_all(&dir);
}
