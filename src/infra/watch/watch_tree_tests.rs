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

/// 1 watch per dir git does not ignore: 0 in `target`, `node_modules`, `.git`, a nested repo, a
/// link to `/`.
#[test]
fn tree_dirs_skip_ignored_nested_and_links() {
    let work = repo("dirs");
    let mut watch = watch_of(&work);

    let dirs = sorted(tree_dirs(&mut watch, &work, Path::new(""), &mut check_ignore));

    let want: Vec<PathBuf> = ["", "src", "src/deep", "src/deep/deeper"]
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

    assert_eq!(ops.len(), 4);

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

    assert_eq!(gone.len(), 6);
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

    assert_eq!(ops.len(), if PER_DIR { 4 } else { 1 });
    assert_eq!(watch.trees.contains_key(&work), PER_DIR);

    if !PER_DIR {
        assert_eq!(
            format!("{ops:?}"),
            format!("{:?}", vec![notify::PathOp::watch_recursive(work.clone())])
        );
    }

    std::fs::remove_dir_all(&work).unwrap();
}
