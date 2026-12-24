use super::super::{HashMap, check_ignore};
use super::*;
use std::process::Command;

fn repo(name: &str) -> PathBuf {
    let base = super::super::canon(&std::env::temp_dir()).join(format!("ch-watch-tree-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);

    std::fs::create_dir_all(&base).unwrap();

    let script = "git init -q -b main . && printf 'target/\\nnode_modules/\\n' > .gitignore \
        && mkdir -p src/deep/deeper target/debug/deps node_modules/pkg/lib nested/inner \
        && git -C nested init -q && ln -s / root-link";
    let status = Command::new("sh")
        .arg("-c")
        .arg(script)
        .current_dir(&base)
        .status()
        .unwrap();

    assert!(status.success());

    base
}

fn watch_of(work: &Path) -> Watch {
    Watch {
        threads: "/d/threads".into(),
        gits: vec![work.join(".git")],
        works: vec![work.to_path_buf()],
        plain: HashSet::new(),
        ignores: HashMap::new(),
        trees: HashMap::new(),
    }
}

fn sorted(dirs: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut dirs = dirs;

    dirs.sort();
    dirs
}

/// 0 watches in ignored dirs, `.git`, a nested repo (but its top) or a link to `/`.
#[test]
fn tree_dirs_skip_ignored_nested_and_links() {
    let work = repo("dirs");
    let mut watch = watch_of(&work);

    let dirs = sorted(tree_dirs(&mut watch, &work, Path::new(""), &mut check_ignore));

    let want: Vec<PathBuf> = ["", "nested", "src", "src/deep", "src/deep/deeper"]
        .iter()
        .map(PathBuf::from)
        .collect();

    assert_eq!(dirs, want);
    assert_eq!(watch.verdict(&work, Path::new("target/debug")), Some(true));
    assert_eq!(watch.verdict(&work, Path::new("src/deep")), Some(false));

    std::fs::remove_dir_all(&work).unwrap();
}

/// A new dir (with subdirs): its watches; a new dir in an ignored one, a file: 0.
#[test]
fn came_dirs_get_watches_unless_ignored() {
    let work = repo("came");
    let mut watch = watch_of(&work);
    let ops = watch_tree(&mut watch, &work, &mut check_ignore);

    assert_eq!(ops.len(), 5);

    std::fs::create_dir_all(work.join("src/new/inner")).unwrap();
    std::fs::create_dir_all(work.join("target/release")).unwrap();
    std::fs::write(work.join("src/file.rs"), "").unwrap();

    let came = [
        work.join("src/new"),
        work.join("target/release"),
        work.join("src/file.rs"),
    ];
    let ops = watch_came(&mut watch, &came, &mut check_ignore);

    let watched = sorted(ops.iter().map(|op| op.as_path().to_path_buf()).collect());

    assert_eq!(watched, [work.join("src/new"), work.join("src/new/inner")]);
    assert!(watch.trees[&work].contains(&work.join("src/new/inner")));

    let gone = unwatch_tree(&mut watch, &work).unwrap();

    assert_eq!(gone.len(), 7);
    assert!(watch.trees.is_empty());

    std::fs::remove_dir_all(&work).unwrap();
}

/// A `.gitignore` edit: the dirs it ignores now lose their watches, they get them back after.
#[test]
fn gitignore_edit_walks_tree_again() {
    let work = repo("retree");
    let mut watch = watch_of(&work);
    let _ = watch_tree(&mut watch, &work, &mut check_ignore);
    let gitignore = [work.join(".gitignore")];

    std::fs::write(&gitignore[0], "target/\nnode_modules/\nsrc/deep/\n").unwrap();

    let ops = retree_ops(&mut watch, &gitignore, &mut check_ignore);

    assert_eq!(ops.len(), 2);
    assert!(!watch.trees[&work].contains(&work.join("src/deep")));

    std::fs::write(&gitignore[0], "target/\nnode_modules/\n").unwrap();

    let ops = retree_ops(&mut watch, &gitignore, &mut check_ignore);

    assert_eq!(ops.len(), 2);
    assert!(watch.trees[&work].contains(&work.join("src/deep/deeper")));

    std::fs::remove_dir_all(&work).unwrap();
}

/// `FSEvents`: 1 recursive root per work tree (1 root, 1 fd); inotify: 1 watch per dir.
#[test]
fn work_tree_root_is_recursive_on_macos() {
    let work = repo("root");
    let mut watch = watch_of(&work);

    let ops = super::super::runtime::root_ops(&mut watch, &work);

    assert_eq!(ops.len(), if PER_DIR { 5 } else { 1 });
    assert_eq!(watch.trees.contains_key(&work), PER_DIR);

    if !PER_DIR {
        assert_eq!(
            format!("{ops:?}"),
            format!("{:?}", vec![notify::PathOp::watch_recursive(work.clone())])
        );
    }

    std::fs::remove_dir_all(&work).unwrap();
}

/// `git clone tmpl app && rm -rf app/.git`: `app` has normal files then.
#[test]
fn a_nested_repo_without_its_git_dir_is_watched() {
    let work = repo("freed");
    let mut watch = watch_of(&work);
    let _ = watch_tree(&mut watch, &work, &mut check_ignore);
    let marker = [work.join("nested/.git")];
    let edit = [work.join("nested/inner/a.rs")];
    let before = watch.topics(&edit, &mut check_ignore).len();

    std::fs::remove_dir_all(&marker[0]).unwrap();

    let told = watch.topics(&marker, &mut check_ignore).len();
    let came: Vec<PathBuf> = freed(&marker).collect();
    let ops = watch_came(&mut watch, &came, &mut check_ignore);
    let watched = sorted(ops.iter().map(|op| op.as_path().to_path_buf()).collect());

    assert_eq!((before, told, watch.topics(&edit, &mut check_ignore).len()), (0, 1, 1));
    assert_eq!(watched, [work.join("nested"), work.join("nested/inner")]);

    std::fs::remove_dir_all(&work).unwrap();
}

/// A new repo in the tree: its top gets a watch, the rest 0.
#[test]
fn a_new_nested_repo_gets_a_watch_at_its_top() {
    let work = repo("came-nested");
    let mut watch = watch_of(&work);
    let _ = watch_tree(&mut watch, &work, &mut check_ignore);

    std::fs::create_dir_all(work.join("app/.git")).unwrap();
    std::fs::create_dir_all(work.join("app/src")).unwrap();
    std::fs::create_dir_all(work.join("target/app/.git")).unwrap();

    let came = [work.join("app"), work.join("target/app")];
    let _ = watch.topics(&came, &mut check_ignore);
    let ops = watch_came(&mut watch, &came, &mut check_ignore);

    assert_eq!(
        ops.iter().map(notify::PathOp::as_path).collect::<Vec<_>>(),
        [work.join("app")]
    );

    std::fs::remove_dir_all(&work).unwrap();
}

#[test]
fn lost_events_walk_every_tree_again() {
    let work = repo("lost");
    let mut watch = watch_of(&work);
    let _ = watch_tree(&mut watch, &work, &mut check_ignore);

    std::fs::create_dir_all(work.join("src/new/inner")).unwrap();

    let ops = rescan_ops(&mut watch, &mut check_ignore);

    for dir in ["src", "src/new", "src/new/inner"] {
        assert!(ops.iter().any(|op| op.as_path() == work.join(dir)), "{dir}");
    }

    std::fs::remove_dir_all(&work).unwrap();
}
