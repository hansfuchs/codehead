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
    }
}

fn files(paths: &[&str]) -> BTreeSet<String> {
    paths.iter().copied().map(String::from).collect()
}

fn on_main(own: Option<&BTreeSet<String>>) -> MainThread<'_> {
    MainThread {
        created: 100 * MINUTE,
        activity: 110 * MINUTE,
        own,
    }
}

/// A thread on main with 0 record of its files: landed after a commit since its start, with 0
/// uncommitted file of its time.
#[test]
fn a_thread_without_a_record_lands_with_a_commit_after_its_start() {
    let none = || panic!("0 record: 0 read of the committed files");
    let thread = on_main(None);

    let before_a_commit = read(90 * MINUTE, &[]).land(&thread, none);
    let own_file_open = read(120 * MINUTE, &[("a.rs", 105 * MINUTE)]).land(&thread, none);
    let committed = read(120 * MINUTE, &[]).land(&thread, none);
    let later_file_open = read(120 * MINUTE, &[("a.rs", 90 * MINUTE), ("b.rs", 130 * MINUTE)]).land(&thread, none);

    assert_eq!(before_a_commit, Land::Main, "0 commit since its start");
    assert_eq!(own_file_open, Land::Main, "a file of its time is uncommitted");
    assert_eq!(committed, Land::Landed);
    assert_eq!(later_file_open, Land::Landed, "files changed before / after its time");
}

/// A thread that changed 0 files: 0 code, though another thread committed since its start.
#[test]
fn a_thread_with_0_edits_never_lands_on_a_commit_of_another_thread() {
    let own = files(&[]);

    let land = read(120 * MINUTE, &[]).land(&on_main(Some(&own)), || files(&["b.rs"]).into_iter().collect());

    assert_eq!(land, Land::NoCode);
}

/// A thread with a record: its own files decide, never the time of a file.
#[test]
fn a_thread_with_a_record_lands_when_its_files_are_committed() {
    let own = files(&["a.rs"]);
    let thread = on_main(Some(&own));
    let committed = |paths: &[&str]| files(paths).into_iter().collect::<HashSet<String>>();

    let own_file_open = read(120 * MINUTE, &[("a.rs", 200 * MINUTE)]).land(&thread, || committed(&["a.rs"]));
    let other_file_open = read(120 * MINUTE, &[("b.rs", 105 * MINUTE)]).land(&thread, || committed(&["a.rs"]));
    let other_commit = read(120 * MINUTE, &[]).land(&thread, || committed(&["b.rs"]));
    let before_a_commit = read(90 * MINUTE, &[]).land(&thread, || committed(&[]));

    assert_eq!(
        own_file_open,
        Land::Main,
        "its file changed again after its time: still open"
    );
    assert_eq!(other_file_open, Land::Landed, "a file of another thread is open");
    assert_eq!(other_commit, Land::NoCode, "its file back as it was, 0 commit of it");
    assert_eq!(before_a_commit, Land::Main);
}

#[test]
fn committed_since_lists_the_files_of_the_later_commits() {
    let dir = std::env::temp_dir().join(format!("codehead-landed-main-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();
    sh(
        &dir,
        "git init -q && git config user.email t@t && git config user.name t \
         && echo a > old.rs && git add -A && GIT_COMMITTER_DATE='1000000000 +0000' git commit -qm old \
         && mkdir src && echo b > 'src/new file.rs' && git add -A && GIT_COMMITTER_DATE='1000005000 +0000' git commit -qm new",
    );

    let files = committed_since(&dir, 1_000_003_000_000);

    assert_eq!(files, HashSet::from(["src/new file.rs".to_string()]));

    let _ = std::fs::remove_dir_all(dir);
}
