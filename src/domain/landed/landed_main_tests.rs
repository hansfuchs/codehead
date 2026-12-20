use super::*;
use crate::infra::fixture::sh;

const MINUTE: u64 = 60_000;

fn read(head: u64, dirty: &[(&str, u64)]) -> MainRead {
    MainRead {
        head,
        oid: "head".into(),
        dirty: dirty
            .iter()
            .map(|(path, changed)| (path.to_string(), *changed))
            .collect(),
        unpushed: HashSet::new(),
    }
}

fn files(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().copied().map(String::from).collect()
}

fn on_main<'a>(own: Option<&'a BTreeSet<String>>, commits: &'a [String]) -> MainThread<'a> {
    MainThread {
        created: 100 * MINUTE,
        activity: 110 * MINUTE,
        own,
        commits,
    }
}

fn commit(oid: &str, at: u64, paths: &[&str]) -> Commit {
    Commit {
        at,
        oid: oid.into(),
        files: paths.iter().copied().map(String::from).collect(),
    }
}

/// A thread whose files are unknown: the commit of another thread or of the owner never lands
/// it; its own commit (codehead made it) does.
#[test]
fn a_thread_with_unknown_files_lands_only_with_its_own_commit() {
    let none = || panic!("0 own commit: 0 read of the commits");
    let own_commits = ["c1".to_string()];
    let theirs = vec![commit("c9", 120 * MINUTE, &["a.rs"])];
    let mine = vec![commit("c1", 115 * MINUTE, &["a.rs"]), commit("c9", 120 * MINUTE, &[])];

    let foreign_commit = read(120 * MINUTE, &[]).land(&on_main(None, &[]), none);
    let own_file_open = read(120 * MINUTE, &[("a.rs", 105 * MINUTE)]).land(&on_main(None, &own_commits), none);
    let other_head = read(120 * MINUTE, &[]).land(&on_main(None, &own_commits), || theirs.clone());
    let committed = read(120 * MINUTE, &[]).land(&on_main(None, &own_commits), || mine.clone());

    assert_eq!(
        foreign_commit,
        (Land::Main, 0),
        "a commit since its start says 0 about its work"
    );
    assert_eq!(own_file_open, (Land::Main, 0), "a file of its time is uncommitted");
    assert_eq!(other_head, (Land::Main, 0), "its commit is not on HEAD");
    assert_eq!(committed, (Land::Landed, 115 * MINUTE));
}

/// A thread that changed 0 files: 0 code, though another thread committed since its start.
#[test]
fn a_thread_with_0_edits_never_lands_on_a_commit_of_another_thread() {
    let own = files(&[]);

    let land = read(120 * MINUTE, &[]).land(&on_main(Some(&own), &[]), || {
        vec![commit("c9", 120 * MINUTE, &["b.rs"])]
    });

    assert_eq!(land, (Land::NoCode, 0));
}

/// A thread with known files: they decide, never the time of a file. Landed at its last commit.
#[test]
fn a_thread_with_known_files_lands_when_they_are_committed() {
    let own = files(&["a.rs"]);
    let thread = on_main(Some(&own), &[]);
    let committed = |paths: &[&str]| vec![commit("c1", 112 * MINUTE, paths), commit("c2", 118 * MINUTE, paths)];

    let own_file_open = read(120 * MINUTE, &[("a.rs", 200 * MINUTE)]).land(&thread, || committed(&["a.rs"]));
    let other_file_open = read(120 * MINUTE, &[("b.rs", 105 * MINUTE)]).land(&thread, || committed(&["a.rs"]));
    let other_commit = read(120 * MINUTE, &[]).land(&thread, || committed(&["b.rs"]));
    let before_a_commit = read(90 * MINUTE, &[]).land(&thread, || committed(&[]));

    assert_eq!(
        own_file_open,
        (Land::Main, 0),
        "its file changed again after its time: still open"
    );
    assert_eq!(
        other_file_open,
        (Land::Landed, 118 * MINUTE),
        "a file of another thread is open"
    );
    assert_eq!(
        other_commit,
        (Land::NoCode, 0),
        "its file back as it was, 0 commit of it"
    );
    assert_eq!(before_a_commit, (Land::Main, 0));
}

/// A commit on main that is not pushed never ships its thread, its files known or not.
#[test]
fn an_unpushed_commit_on_main_is_open() {
    let own = files(&["a.rs"]);
    let own_commits = ["c1".to_string()];

    let commits = || {
        vec![
            commit("c1", 112 * MINUTE, &["a.rs"]),
            commit("c2", 118 * MINUTE, &["b.rs"]),
        ]
    };

    let mut main = read(120 * MINUTE, &[]);

    main.unpushed = HashSet::from(["c1".to_string(), "c2".to_string()]);

    let known = main.land(&on_main(Some(&own), &[]), commits);
    let unknown = main.land(&on_main(None, &own_commits), commits);

    main.unpushed.remove("c1");

    let pushed = main.land(&on_main(Some(&own), &[]), commits);

    assert_eq!(known, (Land::LocalBase(1), 112 * MINUTE), "its own commits only");
    assert_eq!(unknown, (Land::LocalBase(1), 112 * MINUTE));
    assert_eq!(pushed, (Land::Landed, 112 * MINUTE));
}

#[test]
fn committed_since_lists_the_later_commits_with_their_files() {
    let dir = std::env::temp_dir().join(format!("codehead-landed-main-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t \
         && echo a > old.rs && git add -A && GIT_COMMITTER_DATE='1000000000 +0000' git commit -qm old \
         && mkdir src && echo b > 'src/new file.rs' && git add -A && GIT_COMMITTER_DATE='1000005000 +0000' git commit -qm new",
    );

    let commits = committed_since(&dir, 1_000_003_000_000);

    assert_eq!(commits.len(), 1, "{commits:?}");
    assert_eq!(commits[0].at, 1_000_005_000_000);
    assert_eq!(commits[0].oid.len(), 40);
    assert_eq!(commits[0].files, HashSet::from(["src/new file.rs".to_string()]));

    let _ = std::fs::remove_dir_all(dir);
}
